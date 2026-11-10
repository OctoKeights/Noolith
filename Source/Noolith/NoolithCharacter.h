#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Character.h"
#include "NoolithCharacter.generated.h"

class UCameraComponent;
class UNoolithPlayerHudComponent;
class UPointLightComponent;
class USpotLightComponent;

/**
 * First-person player: walk (W A S D), look (mouse), jump (Space), crouch (Ctrl), sprint (Shift).
 *
 * Flying is kept for development: noolith.Fly toggles it (Space or E up, Ctrl or Q down, Shift faster),
 * noolith.Noclip flies through walls. Until a level has been built under it, the player is held out of
 * the world (no gravity, no collision, no movement), so it doesn't fall while the level loads;
 * PlaceAt / PlaceInLevel put it on the ground.
 * The hands and the weapon in them show under the camera (UNoolithPlayerHudComponent).
 * L switches the torch (X-Ray's CTorch: the game's own beam, range and colour, lagging the view a
 * little as the head-mounted torch does).
 * Footsteps sound like the surface underfoot (UNoolithSoundSubsystem::PlayFootstep).
 * Console: noolith.FOV, noolith.MouseSensitivity, noolith.WalkSpeed.
 */
UCLASS()
class NOOLITH_API ANoolithCharacter : public ACharacter
{
	GENERATED_BODY()

public:
	ANoolithCharacter();

	virtual void BeginPlay() override;
	virtual void Tick(float DeltaSeconds) override;
	virtual void SetupPlayerInputComponent(UInputComponent* PlayerInputComponent) override;
	virtual void Landed(const FHitResult& Hit) override;
	virtual void Restart() override;

	UFUNCTION(BlueprintCallable, Category = "Noolith")
	void SetFlying(bool bFly);

	UFUNCTION(BlueprintCallable, Category = "Noolith")
	void SetNoclip(bool bNoclip);

	UFUNCTION(BlueprintPure, Category = "Noolith")
	bool IsFlying() const { return bFlying; }

	/** Moves the player onto the ground near the middle of a loaded level and lets it walk. */
	void PlaceInLevel(const FBox& LevelBounds);

	/** Moves the player to a start point (the level's actor spawn), facing Yaw, and lets it walk. */
	void PlaceAt(const FVector& Location, float Yaw);

	/** Holds the player out of the world until the next PlaceAt / PlaceInLevel (a level is loading). */
	void WaitForLevel();

	/** True while held out of the world (from the level map's start until a level is built under it). */
	bool IsWaitingForLevel() const { return bWaitingForLevel; }

	UFUNCTION(BlueprintCallable, Category = "Noolith")
	void SetTorchOn(bool bOn);

	UFUNCTION(BlueprintPure, Category = "Noolith")
	bool IsTorchOn() const { return bTorchOn; }

	static ANoolithCharacter* GetLocal(const UWorld* World);

	/** The first-person hands and the item in them (fed by the game UI subsystem from the game's PlayerHud). */
	UNoolithPlayerHudComponent* GetHandsView() const { return HandsView; }

	/** Sprint held this frame (X-Ray's mcSprint), and a jump started since the last call. */
	bool IsSprinting() const { return bSprinting && !bCantSprint; }
	bool TakeJumped();
	/**
	 * What the actor's condition allows (CActorCondition): no sprinting when out of breath or
	 * overweight, no walking at all when exhausted or far too heavy.
	 */
	void SetMovementLimits(bool bInCantWalk, bool bInCantSprint);

	/** Aiming down the sights: the view's field of view (horizontal degrees; 0 for the normal one). */
	void SetZoomFov(float HorizontalDegrees) { ZoomFov = HorizontalDegrees; }
	/** How fast the view turns now (degrees per second), for the weapon's spread. */
	float GetAngularVelocity() const { return AngularVelocity; }
	/** Dead: no moving or looking, the view sinks to the ground. */
	void SetDead(bool bInDead);
	bool IsDead() const { return bDead; }

private:
	void UpdateMovementKeys(); // W/S, A/D, and up and down while flying (E/Space, Q/Ctrl)
	void MoveForward(float Value);
	void MoveBack(float Value);
	void MoveRight(float Value);
	void MoveLeft(float Value);
	void MoveUp(float Value);
	void MoveDown(float Value);
	void Turn(float Value);
	void LookUp(float Value);
	void StartJump();
	void StopJump();
	void StartCrouch();
	void StopCrouch();
	void StartSprint();
	void StopSprint();
	void ApplyMovementMode();
	void UpdateWaiting(float DeltaSeconds);
	void ToggleTorch();
	void LoadTorch();
	void UpdateTorch(float DeltaSeconds);
	void UpdateFootsteps(float DeltaSeconds);
	void UpdateWading(float DeltaSeconds);
	FVector FootLocation() const;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<UCameraComponent> Camera;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<UNoolithPlayerHudComponent> HandsView;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<USpotLightComponent> Torch;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<UPointLightComponent> TorchOmni;

	bool bFlying = false;
	bool bNoclip = false;
	bool bDead = false;
	float ZoomFov = 0.0f;       // horizontal degrees, 0 = none
	float CurrentFov = 0.0f;    // what the camera has, easing toward the wanted one
	float AngularVelocity = 0.0f;
	FRotator LastView = FRotator::ZeroRotator;
	float DeathSink = 0.0f;     // cm the view has sunk
	bool bSprinting = false;
	bool bCantWalk = false;
	bool bCantSprint = false;
	bool bJumped = false;
	bool bWaitingForLevel = true;
	float StepDistance = 0.0f; // cm walked since the last footstep
	float FallStartZ = 0.0f;
	float IdleWait = 0.0f;     // s waiting with no level loading or game converting

	bool bTorchOn = false;
	bool bTorchLoaded = false;
	FVector2D TorchView = FVector2D::ZeroVector; // the beam's yaw, pitch (radians), lagging the view
	float TorchConverge = 0.0f;                  // radians the beam turns in to meet the view at half its range
	FString TorchSoundOn, TorchSoundOff;
};
