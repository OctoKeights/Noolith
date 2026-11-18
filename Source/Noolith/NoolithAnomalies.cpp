#include "NoolithAnomalies.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithCharacter.h"
#include "NoolithCombat.h"
#include "NoolithItems.h"
#include "NoolithParticles.h"
#include "NoolithPhysics.h"
#include "NoolithPopulation.h"
#include "NoolithScriptEngine.h"
#include "NoolithScripting.h"
#include "NoolithSkeletal.h"
#include "NoolithSound.h"

#include "NoolithData/Ini.h"
#include "NoolithData/LightAnimations.h"

#include "Camera/PlayerCameraManager.h"
#include "Components/AudioComponent.h"
#include "Components/PointLightComponent.h"
#include "Components/SkeletalMeshComponent.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/CharacterMovementComponent.h"
#include "Kismet/GameplayStatics.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "PhysicsEngine/BodyInstance.h"

namespace
{
	// X-Ray space (metres, y up) and Unreal's (cm, z up).
	FVector ZoneFromXray(const float P[3])
	{
		return FVector(P[2], P[0], P[1]) * 100.0f;
	}

	FVector ZoneDirFromXray(const float D[3])
	{
		return FVector(D[2], D[0], D[1]);
	}

	void ZoneToXray(const FVector& V, float Out[3])
	{
		Out[0] = static_cast<float>(V.Y) * 0.01f;
		Out[1] = static_cast<float>(V.Z) * 0.01f;
		Out[2] = static_cast<float>(V.X) * 0.01f;
	}

	FString ZoneText(const std::string& S)
	{
		return UTF8_TO_TCHAR(S.c_str());
	}

	/** Same scale as the level's lamps (noolith.LampIntensity: Unreal intensity of game colour 1). */
	float ZoneLampIntensityScale()
	{
		static const IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.LampIntensity"));
		return Var ? Var->GetFloat() : 5.0f;
	}

	UPointLightComponent* MakeZoneLight(AActor* Owner, USceneComponent* Parent)
	{
		UPointLightComponent* Light = NewObject<UPointLightComponent>(Owner);
		Light->SetupAttachment(Parent);
		Light->SetMobility(EComponentMobility::Movable);
		Light->SetVisibility(false);
		Light->SetCastShadows(false);
		Light->SpecularScale = 0.2f; // as the level's lamps
		Light->bUseInverseSquaredFalloff = false; // X-Ray: saturate(1 - d^2 / range^2)
		Light->LightFalloffExponent = 1.0f;
		Light->SourceRadius = 0.0f;
		Light->RegisterComponent();
		return Light;
	}

	void SetZoneLight(UPointLightComponent* Light, const FVector& Where, const FLinearColor& Colour, float RangeCm)
	{
		const float Brightness = FMath::Max3(Colour.R, Colour.G, Colour.B);
		Light->SetWorldLocation(Where);
		Light->SetLightColor(Brightness > KINDA_SMALL_NUMBER ? Colour / Brightness : FLinearColor::Black);
		Light->SetIntensity(Brightness * ZoneLampIntensityScale());
		Light->SetAttenuationRadius(FMath::Max(1.0f, RangeCm));
		Light->SetVisibility(true);
	}

	ANoolithParticles* PlayZoneParticles(UWorld* World, const FString& Effect, const FTransform& Where, AActor* AttachTo)
	{
		if (!World || Effect.IsEmpty())
		{
			return nullptr;
		}
		FActorSpawnParameters Params;
		Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
		ANoolithParticles* Particles = World->SpawnActor<ANoolithParticles>(ANoolithParticles::StaticClass(), Where, Params);
		if (!Particles)
		{
			return nullptr;
		}
		if (!Particles->Play(Effect, false))
		{
			Particles->Destroy();
			return nullptr;
		}
		if (AttachTo)
		{
			Particles->AttachToActor(AttachTo, FAttachmentTransformRules::KeepWorldTransform);
		}
		return Particles;
	}

	constexpr float ZoneActorRadius = 0.9f; // m: about the actor's model (CActor::Radius)
	constexpr float ZoneActorMass = 80.0f;  // kg
	constexpr float ZoneCreatureMass = 70.0f;
}

// ---- ANoolithZone ------------------------------------------------------------------------------

ANoolithZone::ANoolithZone()
{
	PrimaryActorTick.bCanEverTick = false;
	Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	RootComponent = Root;
}

bool ANoolithZone::Setup(const FNoolithLevelZone& Spawn, const noolith::Ini& Ini)
{
	float Position[3];
	ZoneToXray(Spawn.Where.GetLocation(), Position);
	if (!Zone.Setup(Ini, TCHAR_TO_UTF8(*Spawn.Section), Spawn.Kind, Spawn.State, Position, Spawn.Angles))
	{
		return false;
	}
	Section = Spawn.Section;
#if WITH_EDITOR
	SetActorLabel(FString::Printf(TEXT("zone_%s"), *Section));
#endif
	IdleLight = MakeZoneLight(this, Root);
	BlowoutLight = MakeZoneLight(this, Root);
	// A visual zone's model (burning fuzz, rusty hair), in its startup cycle.
	if (!Spawn.Model.IsEmpty())
	{
		FActorSpawnParameters Params;
		Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
		Model = GetWorld()->SpawnActor<ANoolithAnimatedModel>(ANoolithAnimatedModel::StaticClass(), Spawn.Where, Params);
		if (Model && !Model->Setup(Spawn.Model, ZoneText(Zone.StartupAnimation())))
		{
			Model->Destroy();
			Model = nullptr;
		}
	}
	ShowIdle();
	return true;
}

void ANoolithZone::ShowIdle()
{
	const noolith::game::ZoneSettings& S = Zone.Settings();
	const int32 Want = Zone.Enabled() ? 1 : (S.kind == noolith::game::ZoneKind::Campfire ? 0 : -1);
	if (Want == IdleShown)
	{
		return;
	}
	StopIdle();
	IdleShown = Want;
	if (Want < 0)
	{
		return;
	}
	const FString Particles = ZoneText(Want == 1 ? S.idleParticles : S.disabledParticles);
	const FString Sound = ZoneText(Want == 1 ? S.idleSound : S.disabledSound);
	IdleParticles = PlayZoneParticles(GetWorld(), Particles, GetActorTransform(), this);
	if (!Sound.IsEmpty())
	{
		if (UNoolithSoundSubsystem* Sounds = UNoolithSoundSubsystem::Get(GetWorld()))
		{
			const FVector Where = GetActorLocation();
			IdleSound = Sounds->Play(Sound, &Where, 1.0f, 1.0f, true);
		}
	}
}

void ANoolithZone::StopIdle()
{
	if (IdleParticles)
	{
		IdleParticles->Stop(true);
		IdleParticles = nullptr;
	}
	if (IdleSound)
	{
		IdleSound->Stop();
		IdleSound = nullptr;
	}
}

void ANoolithZone::UpdateLights(const noolith::LightAnimationLibrary* Library)
{
	const noolith::game::ZoneSettings& S = Zone.Settings();
	const FVector Base = ZoneFromXray(Zone.Position());

	float Colour[3];
	float Range = 0.0f;
	if (BlowoutLight && Zone.BlowoutLight(Colour, Range))
	{
		SetZoneLight(BlowoutLight, Base + FVector(0.0f, 0.0f, S.lightHeight * 100.0f), FLinearColor(Colour[0], Colour[1], Colour[2]), Range * 100.0f);
	}
	else if (BlowoutLight && BlowoutLight->IsVisible())
	{
		BlowoutLight->SetVisibility(false);
	}

	float Height = 0.0f;
	if (IdleLight && Zone.IdleLight(Range, Height))
	{
		if (!bIdleAnimationLooked && Library)
		{
			bIdleAnimationLooked = true;
			IdleAnimation = Library->Find(S.idleLightAnimation);
		}
		float Rgba[4] = {1.0f, 1.0f, 1.0f, 1.0f};
		if (IdleAnimation)
		{
			IdleAnimation->Color(Zone.Time(), Rgba);
		}
		const float Fade = S.kind == noolith::game::ZoneKind::Campfire ? Zone.CampfireFade() : 1.0f;
		SetZoneLight(IdleLight, Base + FVector(0.0f, 0.0f, Height * 100.0f), FLinearColor(Rgba[0] * Fade, Rgba[1] * Fade, Rgba[2] * Fade), Range * 100.0f);
	}
	else if (IdleLight && IdleLight->IsVisible())
	{
		IdleLight->SetVisibility(false);
	}
}

void ANoolithZone::PlayAnimation(const FString& Name)
{
	if (Model && !Name.IsEmpty())
	{
		Model->PlayMotion(Name);
	}
}

void ANoolithZone::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
	StopIdle();
	if (Model)
	{
		Model->Destroy();
		Model = nullptr;
	}
	Super::EndPlay(EndPlayReason);
}

// ---- UNoolithAnomalySubsystem ------------------------------------------------------------------

UNoolithAnomalySubsystem* UNoolithAnomalySubsystem::Get(const UWorld* World)
{
	return World ? World->GetSubsystem<UNoolithAnomalySubsystem>() : nullptr;
}

TStatId UNoolithAnomalySubsystem::GetStatId() const
{
	RETURN_QUICK_DECLARE_CYCLE_STAT(UNoolithAnomalySubsystem, STATGROUP_Tickables);
}

bool UNoolithAnomalySubsystem::DoesSupportWorldType(const EWorldType::Type WorldType) const
{
	return WorldType == EWorldType::Game || WorldType == EWorldType::PIE;
}

void UNoolithAnomalySubsystem::Deinitialize()
{
	ClearLevel();
	Super::Deinitialize();
}

void UNoolithAnomalySubsystem::AddLevelZones(TArray<FNoolithLevelZone> Spawns)
{
	ClearLevel();
	UWorld* World = GetWorld();
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World);
	const TSharedPtr<const FNoolithGameConfig> Config = Assets ? FNoolithGameConfig::Get(Assets->GetGameDataDir()) : nullptr;
	const noolith::Ini* Ini = Config ? Config->GetIni() : nullptr;
	if (!World || !Ini)
	{
		return;
	}
	FActorSpawnParameters Params;
	Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
	for (const FNoolithLevelZone& Spawn : Spawns)
	{
		ANoolithZone* Zone = World->SpawnActor<ANoolithZone>(ANoolithZone::StaticClass(), Spawn.Where, Params);
		if (!Zone)
		{
			continue;
		}
		if (!Zone->Setup(Spawn, *Ini))
		{
			Zone->Destroy();
			continue;
		}
		Zones.Add(Zone);
	}
	UE_LOG(LogNoolith, Log, TEXT("Noolith: %d anomalies"), Zones.Num());
}

void UNoolithAnomalySubsystem::ClearLevel()
{
	for (ANoolithZone* Zone : Zones)
	{
		if (IsValid(Zone))
		{
			Zone->Destroy();
		}
	}
	Zones.Reset();
	for (const TPair<FString, TWeakObjectPtr<ANoolithParticles>>& Pair : ObjectParticles)
	{
		if (ANoolithParticles* Particles = Pair.Value.Get())
		{
			Particles->Stop(true);
		}
	}
	ObjectParticles.Reset();
	// Gravity back for whatever a no-gravity zone held.
	for (const uint32 Id : NoGravity)
	{
		if (const FCandidate* C = Find(Id))
		{
			if (ANoolithCharacter* Player = Cast<ANoolithCharacter>(C->Actor.Get()))
			{
				Player->GetCharacterMovement()->GravityScale = 1.0f;
			}
			else if (UPrimitiveComponent* Body = C->Body.Get())
			{
				Body->SetEnableGravity(true);
			}
		}
	}
	NoGravity.Reset();
	Lifts.Reset();
	Bodies.Reset();
	Candidates.Reset();
	CandidateIndex.Reset();
	BodiesTimer = 0.0f;
}

const UNoolithAnomalySubsystem::FCandidate* UNoolithAnomalySubsystem::Find(uint32 Id) const
{
	const int32* Index = CandidateIndex.Find(Id);
	return Index ? &Candidates[*Index] : nullptr;
}

void UNoolithAnomalySubsystem::Gather(ANoolithCharacter* Player)
{
	Candidates.Reset();
	CandidateIndex.Reset();
	auto Add = [this](AActor* Actor, UPrimitiveComponent* Body, noolith::game::ZoneObject& Object) {
		Object.id = Actor->GetUniqueID();
		CandidateIndex.Add(Object.id, Candidates.Num());
		FCandidate& C = Candidates.AddDefaulted_GetRef();
		C.Actor = Actor;
		C.Body = Body;
		C.Object = Object;
	};

	if (Player)
	{
		noolith::game::ZoneObject O;
		FVector Feet = Player->GetActorLocation();
		Feet.Z -= Player->GetSimpleCollisionHalfHeight();
		ZoneToXray(Feet, O.position);
		ZoneToXray(Feet + FVector(0.0f, 0.0f, ZoneActorRadius * 100.0f), O.centre);
		O.radius = ZoneActorRadius;
		O.mass = ZoneActorMass;
		O.speed = static_cast<float>(Player->GetVelocity().Size()) * 0.01f;
		O.creature = true;
		O.alive = !Player->IsDead();
		O.actor = true;
		O.physics = false;
		Add(Player, nullptr, O);
	}

	for (const TWeakObjectPtr<AActor>& Weak : Bodies)
	{
		AActor* Actor = Weak.Get();
		if (!Actor)
		{
			continue;
		}
		noolith::game::ZoneObject O;
		UPrimitiveComponent* Body = nullptr;
		if (const ANoolithAnimatedModel* Creature = Cast<ANoolithAnimatedModel>(Actor))
		{
			const UNoolithHealthComponent* Health = Creature->FindComponentByClass<UNoolithHealthComponent>();
			Body = Creature->GetMesh();
			if (!Health || !Body)
			{
				continue;
			}
			ZoneToXray(Creature->GetActorLocation(), O.position);
			ZoneToXray(Body->Bounds.Origin, O.centre);
			O.radius = FMath::Clamp(static_cast<float>(Body->Bounds.SphereRadius) * 0.01f, 0.3f, 1.5f);
			O.mass = ZoneCreatureMass;
			O.creature = true;
			O.alive = !Health->IsDead();
			O.physics = Body->IsSimulatingPhysics();
		}
		else if (const ANoolithPhysicObject* Object = Cast<ANoolithPhysicObject>(Actor))
		{
			// What the zones feel: things with a skeleton (CCustomZone::feel_touch_contact).
			Body = Object->GetSkeletalMesh();
			if (!Body)
			{
				continue;
			}
			ZoneToXray(Body->Bounds.Origin, O.position);
			ZoneToXray(Body->Bounds.Origin, O.centre);
			O.radius = FMath::Max(0.05f, static_cast<float>(Body->Bounds.SphereRadius) * 0.01f);
			O.mass = Body->IsSimulatingPhysics() ? FMath::Max(0.1f, Body->CalculateMass()) : 10.0f;
			O.speed = static_cast<float>(Body->GetPhysicsLinearVelocity().Size()) * 0.01f;
			O.physics = Body->IsSimulatingPhysics();
			if (const ANoolithItem* Item = Cast<ANoolithItem>(Actor))
			{
				O.artefact = Item->Section.StartsWith(TEXT("af_"));
			}
		}
		else
		{
			continue;
		}
		Add(Actor, Body, O);
	}
}

void UNoolithAnomalySubsystem::Tick(float DeltaTime)
{
	UWorld* World = GetWorld();
	if (!World || Zones.IsEmpty() || DeltaTime <= 0.0f)
	{
		return;
	}
	if (!bLightAnimationsLooked)
	{
		bLightAnimationsLooked = true;
		if (const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World))
		{
			TArray<uint8> Bytes;
			if (FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(Assets->GetGameDataDir(), TEXT("lanims.xr")), FILEREAD_Silent))
			{
				auto Library = std::make_shared<noolith::LightAnimationLibrary>();
				if (Library->Load(noolith::Bytes(Bytes.GetData(), Bytes.GetData() + Bytes.Num())))
				{
					LightAnimations = Library;
				}
			}
		}
	}

	// The level's bodies and creatures, looked for now and then.
	BodiesTimer -= DeltaTime;
	if (BodiesTimer <= 0.0f)
	{
		BodiesTimer = 0.5f;
		Bodies.Reset();
		for (TActorIterator<ANoolithPhysicObject> It(World); It; ++It)
		{
			Bodies.Add(*It);
		}
		for (TActorIterator<ANoolithAnimatedModel> It(World); It; ++It)
		{
			if (It->FindComponentByClass<UNoolithHealthComponent>())
			{
				Bodies.Add(*It);
			}
		}
	}
	ANoolithCharacter* Player = Cast<ANoolithCharacter>(UGameplayStatics::GetPlayerPawn(World, 0));
	Gather(Player);

	float Camera[3] = {0.0f, 0.0f, 0.0f};
	if (const APlayerCameraManager* Cam = UGameplayStatics::GetPlayerCameraManager(World, 0))
	{
		ZoneToXray(Cam->GetCameraLocation(), Camera);
	}

	for (ANoolithZone* Zone : Zones)
	{
		if (!IsValid(Zone))
		{
			continue;
		}
		noolith::game::Zone& Z = Zone->GetZone();
		float Centre[3];
		Z.Centre(Centre);
		Nearby.clear();
		for (const FCandidate& C : Candidates)
		{
			const float Reach = Z.Radius() + C.Object.radius + 1.0f;
			const float Dx = C.Object.centre[0] - Centre[0], Dy = C.Object.centre[1] - Centre[1], Dz = C.Object.centre[2] - Centre[2];
			if (Dx * Dx + Dy * Dy + Dz * Dz <= Reach * Reach)
			{
				Nearby.push_back(C.Object);
			}
		}
		Z.Update(DeltaTime, Nearby, Camera, Frame);
		Apply(Zone, Frame, Player, DeltaTime);
		Zone->UpdateLights(LightAnimations.get());
	}
	UpdateLifts(DeltaTime);
}

void UNoolithAnomalySubsystem::PushBody(UPrimitiveComponent* Body, const FVector& Direction, float Impulse, float Mass)
{
	if (!Body || !Body->IsSimulatingPhysics() || Impulse <= 0.0f)
	{
		return;
	}
	// The impulse (kg m/s) as a change of speed, the same for all of a skeleton's bodies.
	const float Speed = FMath::Min(Impulse / FMath::Max(Mass, 0.1f), 30.0f) * 100.0f;
	const FVector Change = Direction.GetSafeNormal() * Speed;
	if (USkeletalMeshComponent* Skeletal = Cast<USkeletalMeshComponent>(Body))
	{
		for (FBodyInstance* Instance : Skeletal->Bodies)
		{
			if (Instance && Instance->IsInstanceSimulatingPhysics())
			{
				Instance->AddImpulse(Change, true);
			}
		}
		return;
	}
	Body->AddImpulse(Change, NAME_None, true);
}

void UNoolithAnomalySubsystem::Apply(ANoolithZone* Zone, const noolith::game::ZoneFrame& Out, ANoolithCharacter* Player, float DeltaTime)
{
	UWorld* World = GetWorld();
	Zone->ShowIdle();
	if (!Out.animation.empty())
	{
		Zone->PlayAnimation(ZoneText(Out.animation));
	}

	UNoolithSoundSubsystem* Sounds = UNoolithSoundSubsystem::Get(World);
	for (const noolith::game::ZoneFrame::Effect& E : Out.effects)
	{
		const FVector Where = ZoneFromXray(E.position);
		const FCandidate* On = E.object ? Find(E.object) : nullptr;
		PlayZoneParticles(World, ZoneText(E.particles), FTransform(Zone->GetActorRotation(), Where), On ? On->Actor.Get() : nullptr);
		if (Sounds && !E.sound.empty())
		{
			Sounds->Play(ZoneText(E.sound), &Where);
		}
	}

	for (const noolith::game::ZoneFrame::ObjectParticles& P : Out.objectParticles)
	{
		const FString Key = FString::Printf(TEXT("%u:%u:%s"), Zone->GetUniqueID(), P.id, *ZoneText(P.particles));
		if (!P.start)
		{
			TWeakObjectPtr<ANoolithParticles> Found;
			if (ObjectParticles.RemoveAndCopyValue(Key, Found) && Found.IsValid())
			{
				Found->Stop(true);
			}
			continue;
		}
		const FCandidate* On = Find(P.id);
		if (!On || ObjectParticles.Contains(Key))
		{
			continue;
		}
		if (ANoolithParticles* Particles = PlayZoneParticles(World, ZoneText(P.particles), FTransform(ZoneFromXray(On->Object.centre)), On->Actor.Get()))
		{
			ObjectParticles.Add(Key, Particles);
		}
	}

	FNoolithScriptEngine* Engine = nullptr;
	if (UNoolithScriptSubsystem* Scripts = UNoolithScriptSubsystem::Get(World))
	{
		Engine = Scripts->GetEngine();
	}
	for (const noolith::game::ZoneFrame::ObjectHit& H : Out.hits)
	{
		const FCandidate* C = Find(H.id);
		AActor* Actor = C ? C->Actor.Get() : nullptr;
		if (!Actor)
		{
			continue;
		}
		const FVector Direction = ZoneDirFromXray(H.hit.direction);
		if (C->Object.actor)
		{
			if (Engine && Player && !Player->IsDead())
			{
				Engine->HitActor(H.hit);
				if (H.hit.impulse > 0.0f)
				{
					Player->LaunchCharacter(Direction * FMath::Min(H.hit.impulse / ZoneActorMass, 10.0f) * 100.0f, false, false);
				}
			}
			continue;
		}
		if (UNoolithHealthComponent* Health = Actor->FindComponentByClass<UNoolithHealthComponent>())
		{
			Health->ApplyHit(H.hit);
		}
		PushBody(C->Body.Get(), Direction, H.hit.impulse, C->Object.mass);
	}

	for (const noolith::game::ZoneFrame::Pull& P : Out.pulls)
	{
		const FCandidate* C = Find(P.id);
		if (!C)
		{
			continue;
		}
		const FVector Direction = ZoneDirFromXray(P.direction);
		if (C->Object.actor && Player)
		{
			// Pulled in (CPHMovementControl::AddControlVel: an acceleration added to its own).
			UCharacterMovementComponent* Movement = Player->GetCharacterMovement();
			Movement->AddForce(Direction * P.velocity * 100.0f * Movement->Mass);
			continue;
		}
		PushBody(C->Body.Get(), Direction, P.impulse, C->Object.mass);
	}

	const double Now = World->GetTimeSeconds();
	for (const noolith::game::ZoneFrame::Lift& L : Out.lifts)
	{
		using Kind = noolith::game::ZoneFrame::Lift::Kind;
		if (L.kind == Kind::Raise)
		{
			FLift& Lift = Lifts.FindOrAdd(L.id);
			Lift.Target = ZoneFromXray(L.target);
			Lift.Speed = L.strength < 1.0f ? 60.0f : 300.0f;
			Lift.Until = Now + L.time * 0.001;
			continue;
		}
		Lifts.Remove(L.id);
		if (L.kind == Kind::Throw)
		{
			if (const FCandidate* C = Find(L.id))
			{
				PushBody(C->Body.Get(), ZoneDirFromXray(L.direction), L.impulse, C->Object.mass);
			}
		}
	}

	for (const noolith::game::ZoneFrame::Gravity& G : Out.gravity)
	{
		const FCandidate* C = Find(G.id);
		if (!C)
		{
			continue;
		}
		if (C->Object.actor && Player)
		{
			Player->GetCharacterMovement()->GravityScale = G.on ? 1.0f : 0.1f;
		}
		else if (UPrimitiveComponent* Body = C->Body.Get())
		{
			Body->SetEnableGravity(G.on);
		}
		if (G.on)
		{
			NoGravity.Remove(G.id);
		}
		else
		{
			NoGravity.Add(G.id);
		}
	}

	for (const noolith::game::ZoneFrame::SpeedLimit& L : Out.speedLimits)
	{
		const FCandidate* C = Find(L.id);
		if (C && C->Object.actor && Player)
		{
			UCharacterMovementComponent* Movement = Player->GetCharacterMovement();
			Movement->Velocity = Movement->Velocity.GetClampedToMaxSize(L.speed * 100.0f);
		}
	}

	if (!Out.artefacts.empty())
	{
		UNoolithItemSubsystem* Items = UNoolithItemSubsystem::Get(World);
		for (const noolith::game::ZoneFrame::Artefact& A : Out.artefacts)
		{
			const FVector Where = ZoneFromXray(A.position);
			if (Items)
			{
				Items->ThrowOut(ZoneText(A.section), Where, ZoneDirFromXray(A.direction) * A.impulse);
			}
			PlayZoneParticles(World, ZoneText(A.particles), FTransform(Where), nullptr);
			if (Sounds && !A.sound.empty())
			{
				Sounds->Play(ZoneText(A.sound), &Where);
			}
		}
	}
}

void UNoolithAnomalySubsystem::UpdateLifts(float DeltaTime)
{
	const double Now = GetWorld()->GetTimeSeconds();
	for (auto It = Lifts.CreateIterator(); It; ++It)
	{
		const FCandidate* C = Find(It.Key());
		UPrimitiveComponent* Body = C ? C->Body.Get() : nullptr;
		if (!Body || !Body->IsSimulatingPhysics() || Now > It.Value().Until)
		{
			It.RemoveCurrent();
			continue;
		}
		// Telekinesis: drawn toward the point, floating there.
		const FVector Velocity = (It.Value().Target - FVector(Body->Bounds.Origin)).GetClampedToMaxSize(It.Value().Speed);
		if (USkeletalMeshComponent* Skeletal = Cast<USkeletalMeshComponent>(Body))
		{
			Skeletal->SetAllPhysicsLinearVelocity(Velocity);
		}
		else
		{
			Body->SetPhysicsLinearVelocity(Velocity);
		}
	}
}
