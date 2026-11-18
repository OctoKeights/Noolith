#include "NoolithCharacter.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithConversion.h"
#include "NoolithGameUi.h"
#include "NoolithLevelActor.h"
#include "NoolithPlayerHud.h"
#include "NoolithProgress.h"
#include "NoolithSound.h"
#include "NoolithSurfaces.h"
#include "NoolithTorch.h"

#include "NoolithData/GameMaterials.h"

#include "Camera/CameraComponent.h"
#include "Components/CapsuleComponent.h"
#include "Components/InputComponent.h"
#include "Components/PointLightComponent.h"
#include "Components/SpotLightComponent.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/CharacterMovementComponent.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "InputCoreTypes.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Materials/MaterialInterface.h"

static TAutoConsoleVariable<float> CVarNoolithFOV(
	TEXT("noolith.FOV"), 75.0f, TEXT("Field of view in degrees."));

static TAutoConsoleVariable<float> CVarNoolithMouseSensitivity(
	TEXT("noolith.MouseSensitivity"), 1.0f, TEXT("Mouse look speed (1 = default)."));

static TAutoConsoleVariable<float> CVarNoolithWalkSpeed(
	TEXT("noolith.WalkSpeed"), 1.0f, TEXT("Multiplier on walking, sprinting and flying speed."));

namespace
{
	// Roughly a person: 1.8 m tall, eyes at 1.6 m, walking 3 m/s, sprinting 5.5 m/s.
	constexpr float CapsuleRadius = 35.0f;
	constexpr float CapsuleHalfHeight = 90.0f;
	constexpr float EyeHeight = 70.0f; // above the capsule centre
	constexpr float WalkSpeed = 300.0f;
	constexpr float SprintSpeed = 550.0f;
	constexpr float FlySpeed = 1500.0f;
	constexpr float FlySprintSpeed = 5000.0f;

	// CTorch (Torch.cpp): the beam follows the view with a lag, faster the further behind it is,
	// never more than 30 degrees behind; it starts beside the head (TORCH_OFFSET, OMNI_OFFSET in the
	// head's right, up, forward) and turns in to cross the view at half its range.
	constexpr float TorchInertiaClamp = UE_PI / 6.0f;
	constexpr float TorchInertiaSpeedMax = 7.5f;
	constexpr float TorchInertiaSpeedMin = 0.5f;
	const FVector TorchOffset(-0.3f, 0.2f, 0.1f);  // m: forward, right, up (Unreal order)
	const FVector TorchOmniOffset(-0.1f, 0.2f, 0.1f);

	float AngleNormalizeSigned(float A)
	{
		return FMath::UnwindRadians(A);
	}

	float AngleDifferenceSigned(float A, float B)
	{
		return FMath::UnwindRadians(AngleNormalizeSigned(A) - AngleNormalizeSigned(B));
	}

	/** X-Ray's angle_lerp: move C towards T by at most S * Dt, the short way round. */
	void AngleLerp(float& C, float T, float S, float Dt)
	{
		const float Diff = FMath::UnwindRadians(T - C);
		const float DiffA = FMath::Abs(Diff);
		if (DiffA < 1e-6f)
		{
			return;
		}
		C += Diff / DiffA * FMath::Min(S * Dt, DiffA);
	}

	/** X-Ray's angle_inertion_var. */
	float AngleInertiaVar(float Src, float Tgt, float MinSpeed, float MaxSpeed, float Clamp, float Dt)
	{
		Tgt = AngleNormalizeSigned(Tgt);
		Src = AngleNormalizeSigned(Src);
		const float Speed = FMath::Abs((MaxSpeed - MinSpeed) * AngleDifferenceSigned(Tgt, Src) / Clamp) + MinSpeed;
		AngleLerp(Src, Tgt, Speed, Dt);
		Src = AngleNormalizeSigned(Src);
		const float D = AngleDifferenceSigned(Src, Tgt);
		Src -= D - FMath::Clamp(D, -Clamp, Clamp);
		return Src;
	}

	/** Same scale as the level's lamps (noolith.LampIntensity: Unreal intensity of game colour 1). */
	float LampIntensityScale()
	{
		static const IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.LampIntensity"));
		return Var ? Var->GetFloat() : 5.0f;
	}

	void SetupLocalLight(ULocalLightComponent* Light)
	{
		Light->SetMobility(EComponentMobility::Movable);
		Light->SetVisibility(false);
		Light->SetCastShadows(false);
		Light->SpecularScale = 0.2f; // as the level's lamps
		if (UPointLightComponent* Point = Cast<UPointLightComponent>(Light))
		{
			Point->bUseInverseSquaredFalloff = false; // X-Ray: saturate(1 - d^2 / range^2)
			Point->LightFalloffExponent = 1.0f;
			Point->SourceRadius = 0.0f;
		}
	}

	void SetLightColour(ULocalLightComponent* Light, const FLinearColor& Colour, float Range)
	{
		const float Brightness = FMath::Max3(Colour.R, Colour.G, Colour.B);
		Light->SetLightColor(Brightness > KINDA_SMALL_NUMBER ? Colour / Brightness : FLinearColor::Black);
		Light->SetIntensity(Brightness * LampIntensityScale());
		Light->SetAttenuationRadius(FMath::Max(1.0f, Range));
	}
}

ANoolithCharacter::ANoolithCharacter()
{
	PrimaryActorTick.bCanEverTick = true;
	GetCapsuleComponent()->InitCapsuleSize(CapsuleRadius, CapsuleHalfHeight);

	Camera = CreateDefaultSubobject<UCameraComponent>(TEXT("Camera"));
	Camera->SetupAttachment(GetCapsuleComponent());
	Camera->SetRelativeLocation(FVector(0.0f, 0.0f, EyeHeight));
	Camera->bUsePawnControlRotation = true;
	HandsView = CreateDefaultSubobject<UNoolithPlayerHudComponent>(TEXT("HandsView"));

	Torch = CreateDefaultSubobject<USpotLightComponent>(TEXT("Torch"));
	Torch->SetupAttachment(GetCapsuleComponent());
	Torch->SetUsingAbsoluteLocation(true); // placed and aimed every frame (UpdateTorch)
	Torch->SetUsingAbsoluteRotation(true);
	SetupLocalLight(Torch);
	TorchOmni = CreateDefaultSubobject<UPointLightComponent>(TEXT("TorchOmni"));
	TorchOmni->SetupAttachment(GetCapsuleComponent());
	TorchOmni->SetUsingAbsoluteLocation(true);
	SetupLocalLight(TorchOmni);

	bUseControllerRotationYaw = true;
	UCharacterMovementComponent* Move = GetCharacterMovement();
	Move->MaxWalkSpeed = WalkSpeed;
	Move->MaxWalkSpeedCrouched = 150.0f;
	Move->JumpZVelocity = 420.0f;
	Move->AirControl = 0.3f;
	Move->GetNavAgentPropertiesRef().bCanCrouch = true;
	Move->MaxFlySpeed = FlySpeed;
	Move->BrakingDecelerationFlying = 4000.0f;
	Move->SetCrouchedHalfHeight(55.0f);
}

ANoolithCharacter* ANoolithCharacter::GetLocal(const UWorld* World)
{
	const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	return PC ? Cast<ANoolithCharacter>(PC->GetPawn()) : nullptr;
}

void ANoolithCharacter::BeginPlay()
{
	Super::BeginPlay();
	ApplyMovementMode(); // out of the world until a level is placed under us
	if (HandsView)
	{
		HandsView->Setup(Camera);
	}
}

void ANoolithCharacter::Restart()
{
	Super::Restart(); // (resets the movement mode to walking, which would make us fall)
	ApplyMovementMode();
}

void ANoolithCharacter::WaitForLevel()
{
	bWaitingForLevel = true;
	IdleWait = 0.0f;
	bTorchLoaded = false; // the next level may be another game's
	ApplyMovementMode();
}

void ANoolithCharacter::UpdateWaiting(float DeltaSeconds)
{
	if (!bWaitingForLevel)
	{
		return;
	}
	// Nothing is loading (no level asked for, or it failed): let the player go after a while.
	// (Converting a game, or preparing a level's meshes, comes before the level is built.)
	const UNoolithGameUiSubsystem* GameUi = UNoolithGameUiSubsystem::Get(GetWorld());
	bool bLoading = NoolithIsConverting() || FNoolithProgress::IsAnyRunning() || (GameUi && GameUi->IsMenuActive());
	for (TActorIterator<ANoolithLevelActor> It(GetWorld()); It && !bLoading; ++It)
	{
		bLoading = It->IsBuilding();
	}
	IdleWait = bLoading ? 0.0f : IdleWait + DeltaSeconds;
	if (IdleWait > 3.0f)
	{
		bWaitingForLevel = false;
		ApplyMovementMode();
	}
}

void ANoolithCharacter::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	UpdateWaiting(DeltaSeconds);
	UpdateMovementKeys();
	// The field of view: the game's, or the weapon's zoom (eased in over about a quarter second, zoom_rotate_time).
	const float WantedFov = ZoomFov > 0.0f ? ZoomFov : FMath::Clamp(CVarNoolithFOV.GetValueOnGameThread(), 30.0f, 140.0f);
	CurrentFov = CurrentFov <= 0.0f ? WantedFov : FMath::FInterpTo(CurrentFov, WantedFov, DeltaSeconds, 12.0f);
	Camera->SetFieldOfView(CurrentFov);
	// How fast the view turns (the weapon spreads more while it does).
	if (const AController* C = GetController())
	{
		const FRotator View = C->GetControlRotation();
		if (DeltaSeconds > 0.0f)
		{
			const FRotator Delta = (View - LastView).GetNormalized();
			AngularVelocity = FMath::Sqrt(FMath::Square(Delta.Yaw) + FMath::Square(Delta.Pitch)) / DeltaSeconds;
		}
		LastView = View;
	}
	if (bDead && DeathSink < 140.0f)
	{
		// The view drops to the ground as the actor falls (CActor::Die's camera).
		const float Step = FMath::Min(140.0f - DeathSink, 220.0f * DeltaSeconds);
		DeathSink += Step;
		Camera->AddRelativeLocation(FVector(0.0f, 0.0f, -Step));
	}
	const float Speed = FMath::Max(0.1f, CVarNoolithWalkSpeed.GetValueOnGameThread());
	UCharacterMovementComponent* Move = GetCharacterMovement();
	Move->MaxWalkSpeed = bCantWalk ? 0.0f : ((bSprinting && !bCantSprint) ? SprintSpeed : WalkSpeed) * Speed;
	Move->MaxFlySpeed = (bSprinting ? FlySprintSpeed : FlySpeed) * Speed;
	UpdateWading(DeltaSeconds);
	UpdateFootsteps(DeltaSeconds);
	UpdateTorch(DeltaSeconds);
}

void ANoolithCharacter::SetDead(bool bInDead)
{
	if (bDead == bInDead)
	{
		return;
	}
	bDead = bInDead;
	if (bDead)
	{
		bCantWalk = true;
		bSprinting = false;
		GetCharacterMovement()->StopMovementImmediately();
		if (APlayerController* PC = Cast<APlayerController>(GetController()))
		{
			PC->SetIgnoreLookInput(true);
		}
	}
	else
	{
		// Alive again (a game loaded): the view back where it belongs.
		Camera->AddRelativeLocation(FVector(0.0f, 0.0f, DeathSink));
		DeathSink = 0.0f;
		bCantWalk = false;
		if (APlayerController* PC = Cast<APlayerController>(GetController()))
		{
			PC->ResetIgnoreLookInput();
		}
	}
}

void ANoolithCharacter::UpdateWading(float DeltaSeconds)
{
	// X-Ray (CPHContactBodyEffector): a body touching a "slow down" material (water) is held back by a
	// drag of 10000 (1 - flotation)^2 |v| v, limited to stopping it in one physics step (20 ms). The
	// surface is the highest one across the capsule's height, as the body touches the water's surface.
	UCharacterMovementComponent* Move = GetCharacterMovement();
	UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld());
	const noolith::GameMaterialLibrary* Library = Surfaces ? Surfaces->GetMaterials() : nullptr;
	if (bFlying || !Library || DeltaSeconds <= 0.0f || !Move->IsMovingOnGround())
	{
		return;
	}
	const float HalfHeight = GetCapsuleComponent()->GetScaledCapsuleHalfHeight();
	FNoolithSurfaceHit Hit;
	if (!Surfaces->FindSurface(GetActorLocation(), HalfHeight, HalfHeight, Hit) || Hit.MaterialIndex < 0 ||
		Hit.MaterialIndex >= static_cast<int32>(Library->Materials().size()))
	{
		return;
	}
	const noolith::GameMaterial& Material = Library->Materials()[Hit.MaterialIndex];
	if ((Material.flags & noolith::GameMaterial::SlowDown) == 0)
	{
		return;
	}
	constexpr float Mass = 80.0f;      // kg, the actor's ph_mass
	constexpr float PhysicsStep = 0.02f; // s, X-Ray's fixed physics step
	const float Effect = 10000.0f * (1.0f - Material.flotation) * (1.0f - Material.flotation);
	FVector Velocity = Move->Velocity;
	for (float T = 0.0f; T < DeltaSeconds; T += PhysicsStep)
	{
		const float Step = FMath::Min(PhysicsStep, DeltaSeconds - T);
		const float Speed = static_cast<float>(FVector2D(Velocity).Size()) * 0.01f; // m/s
		const float Removed = FMath::Min(Speed * Effect * Step / Mass, 1.0f);
		Velocity.X -= Velocity.X * Removed;
		Velocity.Y -= Velocity.Y * Removed;
	}
	Move->Velocity = Velocity;
}

FVector ANoolithCharacter::FootLocation() const
{
	return GetActorLocation() - FVector(0.0f, 0.0f, GetCapsuleComponent()->GetScaledCapsuleHalfHeight());
}

void ANoolithCharacter::UpdateFootsteps(float DeltaSeconds)
{
	const UCharacterMovementComponent* Move = GetCharacterMovement();
	if (bFlying || bWaitingForLevel || !Move->IsMovingOnGround())
	{
		StepDistance = 0.0f;
		if (Move->IsFalling())
		{
			FallStartZ = FMath::Max(FallStartZ, static_cast<float>(GetActorLocation().Z));
		}
		return;
	}
	FallStartZ = static_cast<float>(GetActorLocation().Z);
	const float Speed = static_cast<float>(GetVelocity().Size2D());
	if (Speed < 30.0f)
	{
		StepDistance = 0.0f;
		return;
	}
	// One footstep per stride length: about two steps a second walking, three running.
	const bool bRun = bSprinting && Speed > WalkSpeed * 1.2f;
	const bool bCrouched = bIsCrouched;
	const float Stride = bCrouched ? 90.0f : bRun ? 170.0f : 150.0f;
	StepDistance += Speed * DeltaSeconds;
	if (StepDistance < Stride)
	{
		return;
	}
	StepDistance -= Stride;
	if (UNoolithSoundSubsystem* Sound = UNoolithSoundSubsystem::Get(GetWorld()))
	{
		Sound->PlayFootstep(FootLocation(), bCrouched ? ENoolithStep::Crouch : bRun ? ENoolithStep::Run : ENoolithStep::Walk);
	}
}

void ANoolithCharacter::Landed(const FHitResult& Hit)
{
	Super::Landed(Hit);
	const float Drop = FallStartZ - static_cast<float>(GetActorLocation().Z);
	if (!bFlying && Drop > 40.0f)
	{
		if (UNoolithSoundSubsystem* Sound = UNoolithSoundSubsystem::Get(GetWorld()))
		{
			Sound->PlayFootstep(FootLocation(), ENoolithStep::Land, FMath::Clamp(Drop / 150.0f, 0.5f, 1.5f));
		}
	}
	StepDistance = 0.0f;
}

void ANoolithCharacter::SetupPlayerInputComponent(UInputComponent* Input)
{
	Super::SetupPlayerInputComponent(Input);
	// Plain key bindings: no input assets needed while the project is early on.
	// (Movement keys are read in UpdateMovementKeys: Unreal 5.6 only binds real axes, like the mouse's, as axes.)
	Input->BindAxisKey(EKeys::MouseX, this, &ANoolithCharacter::Turn);
	Input->BindAxisKey(EKeys::MouseY, this, &ANoolithCharacter::LookUp);
	Input->BindKey(EKeys::SpaceBar, IE_Pressed, this, &ANoolithCharacter::StartJump);
	Input->BindKey(EKeys::SpaceBar, IE_Released, this, &ANoolithCharacter::StopJump);
	Input->BindKey(EKeys::LeftControl, IE_Pressed, this, &ANoolithCharacter::StartCrouch);
	Input->BindKey(EKeys::LeftControl, IE_Released, this, &ANoolithCharacter::StopCrouch);
	Input->BindKey(EKeys::LeftShift, IE_Pressed, this, &ANoolithCharacter::StartSprint);
	Input->BindKey(EKeys::LeftShift, IE_Released, this, &ANoolithCharacter::StopSprint);
	Input->BindKey(EKeys::L, IE_Pressed, this, &ANoolithCharacter::ToggleTorch);
}

void ANoolithCharacter::UpdateMovementKeys()
{
	const APlayerController* PC = Cast<APlayerController>(Controller);
	if (!PC)
	{
		return;
	}
	auto Axis = [PC](const FKey& Plus, const FKey& Minus)
	{
		return (PC->IsInputKeyDown(Plus) ? 1.0f : 0.0f) - (PC->IsInputKeyDown(Minus) ? 1.0f : 0.0f);
	};
	MoveForward(Axis(EKeys::W, EKeys::S));
	MoveRight(Axis(EKeys::D, EKeys::A));
	const bool bUp = PC->IsInputKeyDown(EKeys::E) || PC->IsInputKeyDown(EKeys::SpaceBar);
	const bool bDown = PC->IsInputKeyDown(EKeys::Q) || PC->IsInputKeyDown(EKeys::LeftControl);
	MoveUp((bUp ? 1.0f : 0.0f) - (bDown ? 1.0f : 0.0f));
}

void ANoolithCharacter::MoveForward(float Value)
{
	if (Value != 0.0f && Controller)
	{
		// Flying follows the view (look up to rise); walking stays level.
		const FRotator View = Controller->GetControlRotation();
		const FVector Direction = bFlying ? View.Vector() : FRotator(0.0f, View.Yaw, 0.0f).Vector();
		AddMovementInput(Direction, Value);
	}
}

void ANoolithCharacter::MoveBack(float Value)
{
	MoveForward(-Value);
}

void ANoolithCharacter::MoveLeft(float Value)
{
	MoveRight(-Value);
}

void ANoolithCharacter::MoveDown(float Value)
{
	MoveUp(-Value);
}

void ANoolithCharacter::MoveRight(float Value)
{
	if (Value != 0.0f && Controller)
	{
		AddMovementInput(FRotationMatrix(FRotator(0.0f, Controller->GetControlRotation().Yaw, 0.0f)).GetUnitAxis(EAxis::Y), Value);
	}
}

void ANoolithCharacter::MoveUp(float Value)
{
	if (Value != 0.0f && bFlying)
	{
		AddMovementInput(FVector::UpVector, Value);
	}
}

void ANoolithCharacter::Turn(float Value)
{
	AddControllerYawInput(Value * CVarNoolithMouseSensitivity.GetValueOnGameThread());
}

void ANoolithCharacter::LookUp(float Value)
{
	AddControllerPitchInput(-Value * CVarNoolithMouseSensitivity.GetValueOnGameThread());
}

void ANoolithCharacter::StartJump()
{
	if (!bFlying && !bCantWalk)
	{
		Jump(); // when flying, Space is "up" (MoveUp)
		bJumped = CanJump();
	}
}

bool ANoolithCharacter::TakeJumped()
{
	const bool bWas = bJumped;
	bJumped = false;
	return bWas;
}

void ANoolithCharacter::SetMovementLimits(bool bInCantWalk, bool bInCantSprint)
{
	bCantWalk = bInCantWalk || bDead;
	bCantSprint = bInCantSprint;
}

void ANoolithCharacter::StopJump()
{
	StopJumping();
}

void ANoolithCharacter::StartCrouch()
{
	if (!bFlying)
	{
		Crouch();
	}
}

void ANoolithCharacter::StopCrouch()
{
	UnCrouch();
}

void ANoolithCharacter::StartSprint()
{
	bSprinting = true;
}

void ANoolithCharacter::StopSprint()
{
	bSprinting = false;
}

void ANoolithCharacter::SetFlying(bool bFly)
{
	bFlying = bFly;
	if (!bFly)
	{
		bNoclip = false;
	}
	ApplyMovementMode();
}

void ANoolithCharacter::SetNoclip(bool bInNoclip)
{
	bNoclip = bInNoclip;
	if (bNoclip)
	{
		bFlying = true;
	}
	ApplyMovementMode();
}

void ANoolithCharacter::ApplyMovementMode()
{
	UCharacterMovementComponent* Move = GetCharacterMovement();
	if (bWaitingForLevel)
	{
		// Not in the world yet: no gravity, no collision, no movement.
		Move->StopMovementImmediately();
		Move->SetMovementMode(MOVE_None);
		SetActorEnableCollision(false);
		return;
	}
	Move->SetMovementMode(bFlying ? MOVE_Flying : MOVE_Walking);
	SetActorEnableCollision(!bNoclip);
}

void ANoolithCharacter::PlaceInLevel(const FBox& Bounds)
{
	if (!Bounds.IsValid)
	{
		return;
	}
	UWorld* World = GetWorld();
	const FVector Centre = Bounds.GetCenter();

	// Look for ground near the middle of the level: straight down from above it, then in a widening
	// spiral if the middle is water or a hole. Collision is built over a few frames, so this runs
	// once the level has finished loading.
	FCollisionQueryParams Params(SCENE_QUERY_STAT(NoolithPlace), false, this);
	FVector Spot = Centre + FVector(0.0f, 0.0f, Bounds.GetExtent().Z * 0.5f);
	bool bFound = false;
	for (int32 Ring = 0; Ring < 8 && !bFound; ++Ring)
	{
		const int32 Steps = Ring == 0 ? 1 : 8;
		for (int32 Step = 0; Step < Steps && !bFound; ++Step)
		{
			const float Angle = 2.0f * UE_PI * Step / Steps;
			const FVector Offset(FMath::Cos(Angle) * Ring * 2000.0f, FMath::Sin(Angle) * Ring * 2000.0f, 0.0f);
			const FVector Top(Centre.X + Offset.X, Centre.Y + Offset.Y, Bounds.Max.Z + 1000.0f);
			const FVector Bottom(Top.X, Top.Y, Bounds.Min.Z - 1000.0f);
			FHitResult Hit;
			if (World && World->LineTraceSingleByChannel(Hit, Top, Bottom, ECC_Visibility, Params))
			{
				Spot = Hit.ImpactPoint + FVector(0.0f, 0.0f, CapsuleHalfHeight + 10.0f);
				bFound = true;
			}
		}
	}
	SetActorLocation(Spot, false, nullptr, ETeleportType::TeleportPhysics);
	bWaitingForLevel = false;
	bFlying |= !bFound; // fly if there's no ground to stand on
	ApplyMovementMode();
	if (!bFound)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: no ground found to stand on; flying (noolith.Fly 0 to walk)."));
	}
}

void ANoolithCharacter::PlaceAt(const FVector& Location, float Yaw)
{
	UWorld* World = GetWorld();
	// The spawn point is on the ground; find the floor just under it so the capsule stands on it.
	FVector Spot = Location + FVector(0.0f, 0.0f, CapsuleHalfHeight + 10.0f);
	FCollisionQueryParams Params(SCENE_QUERY_STAT(NoolithPlaceAt), false, this);
	FHitResult Hit;
	bool bFound = false;
	if (World && World->LineTraceSingleByChannel(Hit, Location + FVector(0.0f, 0.0f, 150.0f), Location - FVector(0.0f, 0.0f, 500.0f), ECC_Visibility, Params))
	{
		Spot = Hit.ImpactPoint + FVector(0.0f, 0.0f, CapsuleHalfHeight + 5.0f);
		bFound = true;
	}
	SetActorLocation(Spot, false, nullptr, ETeleportType::TeleportPhysics);
	if (AController* C = GetController())
	{
		C->SetControlRotation(FRotator(0.0f, Yaw, 0.0f));
	}
	bWaitingForLevel = false;
	bFlying |= !bFound; // fly if there's no ground to stand on
	ApplyMovementMode();
	if (!bFound)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: no ground under the level's start point; flying (noolith.Fly 0 to walk)."));
	}
}

void ANoolithCharacter::ToggleTorch()
{
	SetTorchOn(!bTorchOn);
}

void ANoolithCharacter::LoadTorch()
{
	bTorchLoaded = true;
	FNoolithTorchDef Def;
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	if (Assets)
	{
		NoolithLoadTorchDef(Assets->GetGameDataDir(), Def);
	}
	SetLightColour(Torch, Def.Color, Def.Range);
	SetLightColour(TorchOmni, Def.OmniColor, Def.OmniRange);
	// X-Ray's spot_angle is the whole cone; the beam's shape is its spot texture (light function).
	Torch->SetOuterConeAngle(Def.SpotAngle * 0.5f);
	Torch->SetInnerConeAngle(Def.SpotAngle * 0.5f * 0.95f);
	Torch->SetCastShadows(true); // the game's torch casts shadows
	TorchConverge = UE_HALF_PI - FMath::Atan(Def.Range * 0.01f * 0.5f / FMath::Abs(TorchOffset.Y));
	TorchSoundOn = Def.SoundOn;
	TorchSoundOff = Def.SoundOff;

	UMaterialInterface* Function = LoadObject<UMaterialInterface>(nullptr, TEXT("/Game/Noolith/Materials/M_NoolithTorchLight.M_NoolithTorchLight"));
	FString Error;
	UTexture* Spot = Assets && !Def.SpotTexture.IsEmpty() ? Assets->TryLoadTexture(Def.SpotTexture, Error) : nullptr;
	if (Function && Spot)
	{
		UMaterialInstanceDynamic* Instance = UMaterialInstanceDynamic::Create(Function, this);
		Instance->SetTextureParameterValue(TEXT("Spot"), Spot);
		Instance->SetScalarParameterValue(TEXT("TanHalfAngle"), FMath::Tan(FMath::DegreesToRadians(Def.SpotAngle * 0.5f)));
		Torch->SetLightFunctionMaterial(Instance);
	}
	else
	{
		Torch->SetLightFunctionMaterial(nullptr);
	}
}

void ANoolithCharacter::SetTorchOn(bool bOn)
{
	if (bOn == bTorchOn)
	{
		return;
	}
	if (bOn && !bTorchLoaded)
	{
		LoadTorch();
	}
	bTorchOn = bOn;
	if (bOn && Controller)
	{
		const FRotator View = Controller->GetControlRotation();
		TorchView = FVector2D(FMath::DegreesToRadians(View.Yaw), FMath::DegreesToRadians(FRotator::NormalizeAxis(View.Pitch)));
	}
	UpdateTorch(0.0f);
	Torch->SetVisibility(bOn);
	TorchOmni->SetVisibility(bOn);
	const FString& Sound = bOn ? TorchSoundOn : TorchSoundOff;
	UNoolithSoundSubsystem* Sounds = UNoolithSoundSubsystem::Get(GetWorld());
	if (Sounds && !Sound.IsEmpty())
	{
		const FVector Where = Camera->GetComponentLocation();
		Sounds->Play(Sound, &Where);
	}
}

void ANoolithCharacter::UpdateTorch(float DeltaSeconds)
{
	if (!bTorchOn || !Controller)
	{
		return;
	}
	const FRotator View = Controller->GetControlRotation();
	TorchView.X = AngleInertiaVar(TorchView.X, FMath::DegreesToRadians(View.Yaw), TorchInertiaSpeedMin, TorchInertiaSpeedMax, TorchInertiaClamp, DeltaSeconds);
	TorchView.Y = AngleInertiaVar(TorchView.Y, FMath::DegreesToRadians(FRotator::NormalizeAxis(View.Pitch)), TorchInertiaSpeedMin, TorchInertiaSpeedMax,
		TorchInertiaClamp, DeltaSeconds);
	// Beside the head, as the head turns (the view), the beam lagging behind it.
	const FVector Eye = Camera->GetComponentLocation();
	const FRotationMatrix Head(FRotator(View.Pitch, View.Yaw, 0.0f));
	const auto At = [&](const FVector& Offset)
	{
		return Eye + (Head.GetUnitAxis(EAxis::X) * Offset.X + Head.GetUnitAxis(EAxis::Y) * Offset.Y + Head.GetUnitAxis(EAxis::Z) * Offset.Z) * 100.0f;
	};
	Torch->SetWorldLocationAndRotation(At(TorchOffset),
		FRotator(FMath::RadiansToDegrees(TorchView.Y), FMath::RadiansToDegrees(TorchView.X - TorchConverge), 0.0f));
	TorchOmni->SetWorldLocation(At(TorchOmniOffset));
}

static FAutoConsoleCommandWithWorldAndArgs GNoolithFly(
	TEXT("noolith.Fly"),
	TEXT("noolith.Fly [0|1] - toggle flying (Space/E up, Ctrl/Q down, Shift faster)."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		if (ANoolithCharacter* Player = ANoolithCharacter::GetLocal(World))
		{
			Player->SetFlying(Args.Num() > 0 ? Args[0] != TEXT("0") : !Player->IsFlying());
			UE_LOG(LogNoolith, Display, TEXT("Noolith: flying %s"), Player->IsFlying() ? TEXT("on") : TEXT("off"));
		}
	}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithGoto(
	TEXT("noolith.Goto"),
	TEXT("noolith.Goto <x> <y> <z> [pitch] [yaw] - fly to a place (Unreal cm) and look that way; for screenshots of a spot."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		ANoolithCharacter* Player = ANoolithCharacter::GetLocal(World);
		if (!Player || Args.Num() < 3)
		{
			UE_LOG(LogNoolith, Display, TEXT("noolith.Goto <x> <y> <z> [pitch] [yaw]%s"),
				Player ? *FString::Printf(TEXT(" (now at %s)"), *Player->GetActorLocation().ToCompactString()) : TEXT(""));
			return;
		}
		Player->SetFlying(true); // so it stays where it's put
		Player->SetActorLocation(FVector(FCString::Atod(*Args[0]), FCString::Atod(*Args[1]), FCString::Atod(*Args[2])), false, nullptr, ETeleportType::TeleportPhysics);
		if (AController* Controller = Player->GetController())
		{
			FRotator View = Controller->GetControlRotation();
			if (Args.Num() > 3)
			{
				View.Pitch = FCString::Atof(*Args[3]);
			}
			if (Args.Num() > 4)
			{
				View.Yaw = FCString::Atof(*Args[4]);
			}
			Controller->SetControlRotation(View);
		}
		UE_LOG(LogNoolith, Display, TEXT("Noolith: at %s"), *Player->GetActorLocation().ToCompactString());
	}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithNoclip(
	TEXT("noolith.Noclip"),
	TEXT("noolith.Noclip [0|1] - fly through walls."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		if (ANoolithCharacter* Player = ANoolithCharacter::GetLocal(World))
		{
			const bool bOn = Args.Num() > 0 ? Args[0] != TEXT("0") : !Player->GetActorEnableCollision();
			Player->SetNoclip(bOn);
			UE_LOG(LogNoolith, Display, TEXT("Noolith: noclip %s"), bOn ? TEXT("on") : TEXT("off"));
		}
	}));
