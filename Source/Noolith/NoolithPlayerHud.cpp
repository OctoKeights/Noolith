#include "NoolithPlayerHud.h"
#include "NoolithLog.h"
#include "NoolithParticles.h"
#include "NoolithScriptEngine.h"
#include "NoolithSkeletal.h"

#include "NoolithData/Game/PlayerHud.h"
#include "NoolithData/LevelSpawn.h"

#include "Components/PointLightComponent.h"
#include "Components/SkeletalMeshComponent.h"
#include "Engine/World.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "UnrealClient.h"

namespace
{
	FString ToF(const std::string& Text)
	{
		return FString(UTF8_TO_TCHAR(Text.c_str()));
	}

	/** X-Ray's position (metres) and heading, pitch, bank (degrees) in front of a parent -> the relative transform. */
	FTransform HudOffset(const float Position[3], const float Hpb[3])
	{
		// Fmatrix::setXYZ(x, y, z) is setHPB(y, x, z): the angles go in as pitch, heading, bank.
		const float Angles[3] = {FMath::DegreesToRadians(Hpb[1]), FMath::DegreesToRadians(Hpb[0]), FMath::DegreesToRadians(Hpb[2])};
		const std::array<float, 12> M = noolith::XrayAnglesToUnreal(Angles, Position);
		const FVector AxisX(M[0], M[1], M[2]), AxisY(M[3], M[4], M[5]), AxisZ(M[6], M[7], M[8]), Origin(M[9], M[10], M[11]);
		FMatrix Matrix = FMatrix::Identity;
		Matrix.SetAxes(&AxisX, &AxisY, &AxisZ, &Origin);
		return FTransform(Matrix);
	}
}

UNoolithPlayerHudComponent::UNoolithPlayerHudComponent()
{
	PrimaryComponentTick.bCanEverTick = true;
	PrimaryComponentTick.bStartWithTickEnabled = false; // only while a shot's light fades
	Random.Initialize(FPlatformTime::Cycles());
}

void UNoolithPlayerHudComponent::TickComponent(float DeltaTime, ELevelTick TickType, FActorComponentTickFunction* ThisTickFunction)
{
	Super::TickComponent(DeltaTime, TickType, ThisTickFunction);
	// CShootingObject::UpdateLight: the flash dies away over light_time.
	LightLeft -= DeltaTime;
	if (!MuzzleLight || LightLeft <= 0.0f || LightTotal <= 0.0f)
	{
		if (MuzzleLight)
		{
			MuzzleLight->SetVisibility(false);
		}
		SetComponentTickEnabled(false);
		return;
	}
	MuzzleLight->SetIntensity(LightIntensity * (LightLeft / LightTotal));
}

FVector UNoolithPlayerHudComponent::GetFirePoint() const
{
	if (Loaded && Item && Item->IsVisible() && !Loaded->fireBone.empty())
	{
		const FName Bone(UTF8_TO_TCHAR(Loaded->fireBone.c_str()));
		if (Item->GetBoneIndex(Bone) != INDEX_NONE)
		{
			// fire_point is in the bone's frame (X-Ray metres: x right, y up, z forward).
			const float* P = Loaded->firePoint;
			return Item->GetSocketTransform(Bone).TransformPosition(FVector(P[2], P[0], P[1]) * 100.0f);
		}
	}
	if (CameraComponent)
	{
		return CameraComponent->GetComponentLocation() + CameraComponent->GetForwardVector() * 60.0f;
	}
	return GetOwner() ? GetOwner()->GetActorLocation() : FVector::ZeroVector;
}

void UNoolithPlayerHudComponent::ShowShot(const FNoolithWeaponFrame& Frame)
{
	UWorld* World = GetWorld();
	if (!Frame.bShot || !World || !CameraComponent)
	{
		return;
	}
	const FVector Forward = CameraComponent->GetForwardVector();
	const FVector Muzzle = GetFirePoint();
	auto Spawn = [&](const FString& Effect, const FVector& Where, const FVector& Direction) {
		if (Effect.IsEmpty())
		{
			return;
		}
		FActorSpawnParameters Params;
		Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
		const FTransform T(FRotationMatrix::MakeFromX(Direction).Rotator(), Where);
		if (ANoolithParticles* P = World->SpawnActor<ANoolithParticles>(ANoolithParticles::StaticClass(), T, Params))
		{
			if (!P->Play(Effect, false))
			{
				P->Destroy();
			}
		}
	};
	// StartFlameParticles / StartSmokeParticles at the barrel's end, along the shot.
	Spawn(Frame.FlameParticles, Muzzle, Forward);
	Spawn(Frame.SmokeParticles, Muzzle, Forward);
	// The shells out of the side (the hud section's shell bone and point).
	if (!Frame.ShellParticles.IsEmpty() && Loaded && Item && !Loaded->shellBone.empty())
	{
		const FName Bone(UTF8_TO_TCHAR(Loaded->shellBone.c_str()));
		if (Item->GetBoneIndex(Bone) != INDEX_NONE)
		{
			const float* P = Loaded->shellPoint;
			const FVector Where = Item->GetSocketTransform(Bone).TransformPosition(FVector(P[2], P[0], P[1]) * 100.0f);
			Spawn(Frame.ShellParticles, Where, CameraComponent->GetRightVector());
		}
	}
	// The flash of light (light_color, light_range, light_time).
	if (Frame.bLight && Frame.LightTime > 0.0f && Frame.LightRange > 0.0f)
	{
		if (!MuzzleLight)
		{
			MuzzleLight = NewObject<UPointLightComponent>(GetOwner(), TEXT("MuzzleLight"));
			MuzzleLight->SetupAttachment(CameraComponent);
			MuzzleLight->SetCastShadows(false);
			MuzzleLight->bUseInverseSquaredFalloff = false;
			MuzzleLight->SetLightFalloffExponent(2.0f);
			MuzzleLight->RegisterComponent();
		}
		MuzzleLight->SetWorldLocation(Muzzle + Forward * 20.0f);
		MuzzleLight->SetLightColor(Frame.LightColor);
		MuzzleLight->SetAttenuationRadius(Frame.LightRange * 100.0f);
		LightIntensity = 8.0f;
		MuzzleLight->SetIntensity(LightIntensity);
		MuzzleLight->SetVisibility(true);
		LightTotal = LightLeft = Frame.LightTime;
		SetComponentTickEnabled(true);
	}
}

void UNoolithPlayerHudComponent::Setup(USceneComponent* Camera)
{
	if (Hands || !Camera || !GetOwner())
	{
		return;
	}
	CameraComponent = Camera;
	auto Make = [this, Camera](const TCHAR* Name)
	{
		USkeletalMeshComponent* Component = NewObject<USkeletalMeshComponent>(GetOwner(), Name);
		Component->SetCastShadow(false);
		Component->bCastDynamicShadow = false;
		Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
		Component->SetGenerateOverlapEvents(false);
		Component->SetVisibility(false);
		// The hands move with every frame whether or not their bounds are on screen.
		Component->VisibilityBasedAnimTickOption = EVisibilityBasedAnimTickOption::AlwaysTickPoseAndRefreshBones;
		Component->SetupAttachment(Camera);
		Component->RegisterComponent();
		return Component;
	};
	Hands = Make(TEXT("HudHands"));
	Item = Make(TEXT("HudItem"));
}

UNoolithAnimInstance* UNoolithPlayerHudComponent::HandsAnim() const
{
	return Hands ? Cast<UNoolithAnimInstance>(Hands->GetAnimInstance()) : nullptr;
}

UNoolithAnimInstance* UNoolithPlayerHudComponent::ItemAnim() const
{
	return Item ? Cast<UNoolithAnimInstance>(Item->GetAnimInstance()) : nullptr;
}

bool UNoolithPlayerHudComponent::IsWideScreen() const
{
	// UICore::is_widescreen: anything wider than 4:3.
	if (GEngine && GEngine->GameViewport && GEngine->GameViewport->Viewport)
	{
		const FIntPoint Size = GEngine->GameViewport->Viewport->GetSizeXY();
		return Size.Y > 0 && static_cast<float>(Size.X) / static_cast<float>(Size.Y) > 1.4f;
	}
	return true;
}

void UNoolithPlayerHudComponent::Hide()
{
	if (Hands)
	{
		Hands->SetVisibility(false);
	}
	if (Item)
	{
		Item->SetVisibility(false);
	}
	bShowing = false;
	Loaded = nullptr;
	PlayedSerial = -1;
}

void UNoolithPlayerHudComponent::Sync(noolith::game::PlayerHud& Hud)
{
	if (!Hands || !Item)
	{
		return;
	}
	const noolith::game::HudItemDesc* Current = Hud.Visible() ? Hud.Current() : nullptr;
	if (!Current)
	{
		if (bShowing || Loaded)
		{
			Hide();
		}
		return;
	}
	const bool bWide = IsWideScreen();
	if (Current != Loaded)
	{
		Loaded = Current;
		PlayedSerial = -1;
		bShowing = LoadItem(Hud, *Current);
		if (!bShowing)
		{
			Hands->SetVisibility(false);
			Item->SetVisibility(false);
		}
		else
		{
			Place(Hud, bWide);
			bWideShown = bWide;
		}
	}
	if (!bShowing)
	{
		// The models couldn't be loaded: the motions still run their course in the game's hud.
		if (Hud.MotionSerial() != PlayedSerial)
		{
			PlayedSerial = Hud.MotionSerial();
			Hud.SetMotionLength(0.0f);
		}
		return;
	}
	if (bWide != bWideShown)
	{
		Place(Hud, bWide);
		bWideShown = bWide;
	}
	if (Hud.MotionSerial() != PlayedSerial)
	{
		PlayedSerial = Hud.MotionSerial();
		PlayMotion(Hud);
	}
}

bool UNoolithPlayerHudComponent::LoadItem(noolith::game::PlayerHud& Hud, const noolith::game::HudItemDesc& Desc)
{
	UNoolithSkeletalSubsystem* Skeletal = UNoolithSkeletalSubsystem::Get(this);
	if (!Skeletal || !CameraComponent)
	{
		return false;
	}
	FString Error;
	const FString ItemModel = ToF(Desc.visual);
	USkeletalMesh* ItemMesh = Skeletal->LoadSkeletalMesh(ItemModel, Error);
	if (!ItemMesh)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: hud model %s of %s: %s"), *ItemModel, *ToF(Desc.section), *Error);
		return false;
	}
	const TArray<TSharedPtr<const FNoolithAnimSet>> ItemSets = Skeletal->LoadAnimSets(ItemModel);
	Item->SetSkeletalMeshAsset(ItemMesh);
	Item->SetAnimationMode(EAnimationMode::AnimationBlueprint);
	Item->SetAnimInstanceClass(UNoolithAnimInstance::StaticClass());
	if (UNoolithAnimInstance* Anim = ItemAnim())
	{
		Anim->SetAnimSets(ItemSets);
	}

	if (Desc.monolithic)
	{
		// The hands are part of the model: it sits in front of the camera by itself.
		Hands->SetVisibility(false);
		Item->AttachToComponent(CameraComponent, FAttachmentTransformRules::KeepRelativeTransform);
	}
	else
	{
		const FString HandsName = ToF(Hud.HandsVisual());
		if (HandsName.IsEmpty())
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: the game has no [actor_hud] hands model"));
			return false;
		}
		if (HandsModel != HandsName)
		{
			USkeletalMesh* HandsMesh = Skeletal->LoadSkeletalMesh(HandsName, Error);
			if (!HandsMesh)
			{
				UE_LOG(LogNoolith, Warning, TEXT("Noolith: hands model %s: %s"), *HandsName, *Error);
				return false;
			}
			Hands->SetSkeletalMeshAsset(HandsMesh);
			Hands->SetAnimationMode(EAnimationMode::AnimationBlueprint);
			Hands->SetAnimInstanceClass(UNoolithAnimInstance::StaticClass());
			HandsModel = HandsName;
		}
		if (UNoolithAnimInstance* Anim = HandsAnim())
		{
			// The hands' own references, then the item's sets: a hud animation set has the hands' tracks too.
			TArray<TSharedPtr<const FNoolithAnimSet>> Sets = Skeletal->LoadAnimSets(HandsName);
			Sets.Append(ItemSets);
			Anim->SetAnimSets(Sets);
		}
		Hands->AttachToComponent(CameraComponent, FAttachmentTransformRules::KeepRelativeTransform);
		Hands->SetVisibility(true);
		// The item hangs on the hands' anchor bone (ancor_N) for its attach place.
		FName Socket = NAME_None;
		const std::vector<std::string>& Anchors = Hud.Anchors();
		if (Desc.attachPlace >= 0 && Desc.attachPlace < static_cast<int>(Anchors.size()))
		{
			const FName Bone(*ToF(Anchors[static_cast<size_t>(Desc.attachPlace)]));
			if (Hands->GetBoneIndex(Bone) != INDEX_NONE)
			{
				Socket = Bone;
			}
			else
			{
				UE_LOG(LogNoolith, Warning, TEXT("Noolith: hands model %s has no bone %s to hold %s"), *HandsName, *Bone.ToString(), *ItemModel);
			}
		}
		Item->AttachToComponent(Hands, FAttachmentTransformRules::KeepRelativeTransform, Socket);
	}
	Item->SetVisibility(true);
	return true;
}

void UNoolithPlayerHudComponent::Place(noolith::game::PlayerHud& Hud, bool bWide)
{
	if (!Loaded)
	{
		return;
	}
	const noolith::game::HudMeasures& M = Hud.Measures(bWide);
	if (!Loaded->monolithic)
	{
		Hands->SetRelativeTransform(HudOffset(M.handsPosition, M.handsOrientation));
	}
	Item->SetRelativeTransform(HudOffset(M.itemPosition, M.itemOrientation));
}

void UNoolithPlayerHudComponent::PlayMotion(noolith::game::PlayerHud& Hud)
{
	UNoolithAnimInstance* HandsA = Loaded && Loaded->monolithic ? nullptr : HandsAnim();
	UNoolithAnimInstance* ItemA = ItemAnim();
	UNoolithAnimInstance* Lead = HandsA ? HandsA : ItemA;
	if (Hud.Motion().empty() || !Lead)
	{
		Hud.SetMotionLength(0.0f);
		return;
	}
	// player_hud_motion_container::load: the numbered variants when the model has them (one at random), else the name itself.
	const std::vector<std::string> Variants = noolith::game::PlayerHud::MotionVariants(Hud.Motion());
	TArray<FString> Numbered;
	for (size_t I = 1; I < Variants.size(); ++I)
	{
		const FString Name = ToF(Variants[I]);
		if (Lead->MotionLength(Name) >= 0.0f)
		{
			Numbered.Add(Name);
		}
	}
	const FString Chosen = Numbered.Num() > 0 ? Numbered[Random.RandRange(0, Numbered.Num() - 1)] : ToF(Variants[0]);
	float Length = 0.0f;
	if (HandsA && HandsA->Play(Chosen))
	{
		Length = HandsA->MotionLength(Chosen);
	}
	if (ItemA && ItemA->Play(Chosen))
	{
		Length = FMath::Max(Length, ItemA->MotionLength(Chosen));
	}
	if (Length <= 0.0f && !Hud.MotionLoops())
	{
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: no hud motion %s for %s"), *Chosen, Loaded ? *ToF(Loaded->section) : TEXT(""));
	}
	Hud.SetMotionLength(Length);
}
