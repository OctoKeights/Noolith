#pragma once

#include "CoreMinimal.h"
#include "Components/ActorComponent.h"

#include "NoolithPlayerHud.generated.h"

class UPointLightComponent;
class USceneComponent;
class USkeletalMeshComponent;
class UNoolithAnimInstance;
struct FNoolithWeaponFrame;

namespace noolith::game
{
class PlayerHud;
struct HudItemDesc;
} // namespace noolith::game

/**
 * The first-person hands and the item in them, as X-Ray's player_hud shows them: the hands model of
 * [actor_hud] in front of the camera at the item's hands_position/orientation, the item's hud model
 * ([wpn_ak74_hud] item_visual) on the hands' anchor bone at its item_position/orientation (or, for
 * Shadow of Chernobyl's models with the hands inside, the whole model in front of the camera), both
 * playing the motion the game's PlayerHud names (draw, idle, reload, holster) from the converted
 * *_hud_animation sets. What to show and when is the library's (NoolithData/Game/PlayerHud.h); this
 * component only loads the models, places them and plays the motions.
 */
UCLASS(ClassGroup = Noolith, meta = (BlueprintSpawnableComponent))
class NOOLITH_API UNoolithPlayerHudComponent : public UActorComponent
{
	GENERATED_BODY()

public:
	UNoolithPlayerHudComponent();

	virtual void TickComponent(float DeltaTime, ELevelTick TickType, FActorComponentTickFunction* ThisTickFunction) override;

	/** Makes the mesh components under the camera (once). */
	void Setup(USceneComponent* Camera);

	/** A frame: shows what the game's hud holds, starts its new motion, keeps the placing for the screen's shape. */
	void Sync(noolith::game::PlayerHud& Hud);

	/** Hides the models (a level change, the main menu). */
	void Hide();

	/** The weapon fired this frame: the muzzle's flame and smoke, the shells, the flash of light. */
	void ShowShot(const FNoolithWeaponFrame& Frame);

	/** Where the barrel's end is (the hud item's fire bone and point), else in front of the camera. */
	FVector GetFirePoint() const;

	bool IsShowing() const { return bShowing; }

private:
	bool LoadItem(noolith::game::PlayerHud& Hud, const noolith::game::HudItemDesc& Item);
	void Place(noolith::game::PlayerHud& Hud, bool bWide);
	void PlayMotion(noolith::game::PlayerHud& Hud);
	UNoolithAnimInstance* HandsAnim() const;
	UNoolithAnimInstance* ItemAnim() const;
	bool IsWideScreen() const;

	UPROPERTY(Transient)
	TObjectPtr<USceneComponent> CameraComponent;

	UPROPERTY(Transient)
	TObjectPtr<USkeletalMeshComponent> Hands;

	UPROPERTY(Transient)
	TObjectPtr<USkeletalMeshComponent> Item;

	UPROPERTY(Transient)
	TObjectPtr<UPointLightComponent> MuzzleLight;

	float LightLeft = 0.0f, LightTotal = 0.0f, LightIntensity = 0.0f;

	const noolith::game::HudItemDesc* Loaded = nullptr; // the item whose models are on
	FString HandsModel;                                 // the hands model loaded (empty: none yet)
	bool bHandsLoadFailed = false;
	bool bShowing = false;
	bool bWideShown = false;
	int32 PlayedSerial = -1;
	FRandomStream Random;
};
