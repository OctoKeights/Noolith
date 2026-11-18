#include "NoolithPlayerHud.h"
#include "NoolithLog.h"
#include "NoolithParticles.h"
#include "NoolithScriptEngine.h"
#include "NoolithSkeletal.h"
#include "NoolithText.h"

#include "Components/PointLightComponent.h"
#include "Components/SkeletalMeshComponent.h"
#include "Engine/World.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "UnrealClient.h"

namespace
{
	void AddHudMotionVariant(void* User, NoolithStr Name)
	{
		static_cast<TArray<FString>*>(User)->Add(NoolithToString(Name));
	}

	/** X-Ray's position (metres) and heading, pitch, bank (degrees) in front of a parent -> the relative transform. */
	FTransform HudOffset(const float Position[3], const float Hpb[3])
	{
		// Fmatrix::setXYZ(x, y, z) is setHPB(y, x, z): the angles go in as pitch, heading, bank.
		const float Angles[3] = {FMath::DegreesToRadians(Hpb[1]), FMath::DegreesToRadians(Hpb[0]), FMath::DegreesToRadians(Hpb[2])};
		float M[12];
		noolith_xray_angles_to_unreal(Angles, Position, M);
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
	if (bLoaded && Item && Item->IsVisible() && !Loaded.FireBone.IsEmpty())
	{
		const FName Bone(*Loaded.FireBone);
		if (Item->GetBoneIndex(Bone) != INDEX_NONE)
		{
			// fire_point is in the bone's frame (X-Ray metres: x right, y up, z forward).
			const float* P = Loaded.FirePoint;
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
	if (!Frame.ShellParticles.IsEmpty() && bLoaded && Item && !Loaded.ShellBone.IsEmpty())
	{
		const FName Bone(*Loaded.ShellBone);
		if (Item->GetBoneIndex(Bone) != INDEX_NONE)
		{
			const float* P = Loaded.ShellPoint;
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
	bLoaded = false;
	Loaded = FNoolithHudItem();
	PlayedSerial = -1;
}

void UNoolithPlayerHudComponent::Sync(FNoolithScriptEngine& Engine)
{
	if (!Hands || !Item)
	{
		return;
	}
	// The hands' text lives in the game until its next call that gives text: copied out here.
	NoolithHands Now;
	if (!Engine.GetHands(Now) || !Now.visible || !Now.has_item)
	{
		if (bShowing || bLoaded)
		{
			Hide();
		}
		return;
	}
	const bool bWide = IsWideScreen();
	const FString Section = NoolithToString(Now.section);
	if (!bLoaded || Section != Loaded.Section)
	{
		Loaded.Section = Section;
		Loaded.Visual = NoolithToString(Now.visual);
		Loaded.bMonolithic = Now.monolithic;
		Loaded.Anchor = NoolithToString(Now.anchor);
		Loaded.FireBone = NoolithToString(Now.fire_bone);
		Loaded.ShellBone = NoolithToString(Now.shell_bone);
		for (int32 I = 0; I < 3; ++I)
		{
			Loaded.FirePoint[I] = Now.fire_point[I];
			Loaded.ShellPoint[I] = Now.shell_point[I];
		}
		Loaded.Measures[0] = Now.measures[0];
		Loaded.Measures[1] = Now.measures[1];
		bLoaded = true;
		PlayedSerial = -1;
		bShowing = LoadItem(NoolithToString(Now.hands_visual));
		if (!bShowing)
		{
			Hands->SetVisibility(false);
			Item->SetVisibility(false);
		}
		else
		{
			Place(bWide);
			bWideShown = bWide;
		}
	}
	if (!bShowing)
	{
		// The models couldn't be loaded: the motions still run their course in the game's hands.
		if (Now.motion_serial != PlayedSerial)
		{
			PlayedSerial = Now.motion_serial;
			Engine.SetHandsMotionLength(0.0f);
		}
		return;
	}
	if (bWide != bWideShown)
	{
		Place(bWide);
		bWideShown = bWide;
	}
	if (Now.motion_serial != PlayedSerial)
	{
		PlayedSerial = Now.motion_serial;
		Engine.SetHandsMotionLength(PlayMotion(NoolithToString(Now.motion), Now.motion_loops));
	}
}

bool UNoolithPlayerHudComponent::LoadItem(const FString& HandsVisual)
{
	const FNoolithHudItem& Desc = Loaded;
	UNoolithSkeletalSubsystem* Skeletal = UNoolithSkeletalSubsystem::Get(this);
	if (!Skeletal || !CameraComponent)
	{
		return false;
	}
	FString Error;
	const FString ItemModel = Desc.Visual;
	USkeletalMesh* ItemMesh = Skeletal->LoadSkeletalMesh(ItemModel, Error);
	if (!ItemMesh)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: hud model %s of %s: %s"), *ItemModel, *Desc.Section, *Error);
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

	if (Desc.bMonolithic)
	{
		// The hands are part of the model: it sits in front of the camera by itself.
		Hands->SetVisibility(false);
		Item->AttachToComponent(CameraComponent, FAttachmentTransformRules::KeepRelativeTransform);
	}
	else
	{
		const FString HandsName = HandsVisual;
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
		if (!Desc.Anchor.IsEmpty())
		{
			const FName Bone(*Desc.Anchor);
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

void UNoolithPlayerHudComponent::Place(bool bWide)
{
	if (!bLoaded)
	{
		return;
	}
	const NoolithHudMeasures& M = Loaded.Measures[bWide ? 1 : 0];
	if (!Loaded.bMonolithic)
	{
		Hands->SetRelativeTransform(HudOffset(M.hands_position, M.hands_orientation));
	}
	Item->SetRelativeTransform(HudOffset(M.item_position, M.item_orientation));
}

float UNoolithPlayerHudComponent::PlayMotion(const FString& Motion, bool bLoops)
{
	UNoolithAnimInstance* HandsA = bLoaded && Loaded.bMonolithic ? nullptr : HandsAnim();
	UNoolithAnimInstance* ItemA = ItemAnim();
	UNoolithAnimInstance* Lead = HandsA ? HandsA : ItemA;
	if (Motion.IsEmpty() || !Lead)
	{
		return 0.0f;
	}
	// player_hud_motion_container::load: the numbered variants when the model has them (one at random), else the name itself.
	TArray<FString> Variants;
	const FNoolithUtf8 MotionText(Motion);
	noolith_hud_each_motion_variant(MotionText.Str(), &AddHudMotionVariant, &Variants);
	if (Variants.Num() == 0)
	{
		Variants.Add(Motion);
	}
	TArray<FString> Numbered;
	for (int32 I = 1; I < Variants.Num(); ++I)
	{
		if (Lead->MotionLength(Variants[I]) >= 0.0f)
		{
			Numbered.Add(Variants[I]);
		}
	}
	const FString Chosen = Numbered.Num() > 0 ? Numbered[Random.RandRange(0, Numbered.Num() - 1)] : Variants[0];
	float Length = 0.0f;
	if (HandsA && HandsA->Play(Chosen))
	{
		Length = HandsA->MotionLength(Chosen);
	}
	if (ItemA && ItemA->Play(Chosen))
	{
		Length = FMath::Max(Length, ItemA->MotionLength(Chosen));
	}
	if (Length <= 0.0f && !bLoops)
	{
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: no hud motion %s for %s"), *Chosen, *Loaded.Section);
	}
	return Length;
}
