#include "NoolithCharacter.h"
#include "Noolith.h"
#include "NoolithSound.h"

#include "Camera/CameraComponent.h"
#include "Components/CapsuleComponent.h"
#include "Components/InputComponent.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/CharacterMovementComponent.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "InputCoreTypes.h"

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
}

ANoolithCharacter::ANoolithCharacter()
{
	PrimaryActorTick.bCanEverTick = true;
	GetCapsuleComponent()->InitCapsuleSize(CapsuleRadius, CapsuleHalfHeight);

	Camera = CreateDefaultSubobject<UCameraComponent>(TEXT("Camera"));
	Camera->SetupAttachment(GetCapsuleComponent());
	Camera->SetRelativeLocation(FVector(0.0f, 0.0f, EyeHeight));
	Camera->bUsePawnControlRotation = true;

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
	ApplyMovementMode(); // hover until a level is placed under us
}

void ANoolithCharacter::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	Camera->SetFieldOfView(FMath::Clamp(CVarNoolithFOV.GetValueOnGameThread(), 30.0f, 140.0f));
	const float Speed = FMath::Max(0.1f, CVarNoolithWalkSpeed.GetValueOnGameThread());
	UCharacterMovementComponent* Move = GetCharacterMovement();
	Move->MaxWalkSpeed = (bSprinting ? SprintSpeed : WalkSpeed) * Speed;
	Move->MaxFlySpeed = (bSprinting ? FlySprintSpeed : FlySpeed) * Speed;
	UpdateFootsteps(DeltaSeconds);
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
	Input->BindAxisKey(EKeys::W, this, &ANoolithCharacter::MoveForward);
	Input->BindAxisKey(EKeys::S, this, &ANoolithCharacter::MoveBack);
	Input->BindAxisKey(EKeys::D, this, &ANoolithCharacter::MoveRight);
	Input->BindAxisKey(EKeys::A, this, &ANoolithCharacter::MoveLeft);
	Input->BindAxisKey(EKeys::E, this, &ANoolithCharacter::MoveUp);
	Input->BindAxisKey(EKeys::SpaceBar, this, &ANoolithCharacter::MoveUp);
	Input->BindAxisKey(EKeys::Q, this, &ANoolithCharacter::MoveDown);
	Input->BindAxisKey(EKeys::LeftControl, this, &ANoolithCharacter::MoveDown);
	Input->BindAxisKey(EKeys::MouseX, this, &ANoolithCharacter::Turn);
	Input->BindAxisKey(EKeys::MouseY, this, &ANoolithCharacter::LookUp);
	Input->BindKey(EKeys::SpaceBar, IE_Pressed, this, &ANoolithCharacter::StartJump);
	Input->BindKey(EKeys::SpaceBar, IE_Released, this, &ANoolithCharacter::StopJump);
	Input->BindKey(EKeys::LeftControl, IE_Pressed, this, &ANoolithCharacter::StartCrouch);
	Input->BindKey(EKeys::LeftControl, IE_Released, this, &ANoolithCharacter::StopCrouch);
	Input->BindKey(EKeys::LeftShift, IE_Pressed, this, &ANoolithCharacter::StartSprint);
	Input->BindKey(EKeys::LeftShift, IE_Released, this, &ANoolithCharacter::StopSprint);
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
	if (!bFlying)
	{
		Jump(); // when flying, Space is "up" (MoveUp)
	}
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
	const bool bHover = bFlying || bWaitingForLevel;
	GetCharacterMovement()->SetMovementMode(bHover ? MOVE_Flying : MOVE_Walking);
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
	bWaitingForLevel = !bFound; // keep hovering if there's no ground to stand on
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
	bWaitingForLevel = !bFound;
	ApplyMovementMode();
	if (!bFound)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: no ground under the level's start point; flying (noolith.Fly 0 to walk)."));
	}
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
