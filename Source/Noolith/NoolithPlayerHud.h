#pragma once

#include "CoreMinimal.h"
#include "Components/ActorComponent.h"

#include "noolith.h"

#include "NoolithPlayerHud.generated.h"

class UPointLightComponent;
class USceneComponent;
class USkeletalMeshComponent;
class UNoolithAnimInstance;
struct FNoolithWeaponFrame;
class FNoolithScriptEngine;

/** The item in the hands, copied out of the game's NoolithHands (whose text lives in the game). */
struct FNoolithHudItem
{
	FString Section; // the item's hud section
	FString Visual;  // its model
	bool bMonolithic = false; // Shadow of Chernobyl's models with the hands inside
	FString Anchor;  // the hands' bone it hangs on; empty: none
	FString FireBone;
	float FirePoint[3] = {0.0f, 0.0f, 0.0f};
	FString ShellBone;
	float ShellPoint[3] = {0.0f, 0.0f, 0.0f};
	NoolithHudMeasures Measures[2] = {}; // 4:3, then 16:9
};

/**
 * The first-person hands and the item in them, as X-Ray's player_hud shows them: the hands model of
 * [actor_hud] in front of the camera at the item's hands_position/orientation, the item's hud model
 * ([wpn_ak74_hud] item_visual) on the hands' anchor bone at its item_position/orientation (or, for
 * Shadow of Chernobyl's models with the hands inside, the whole model in front of the camera), both
 * playing the motion the game's PlayerHud names (draw, idle, reload, holster) from the converted
 * *_hud_animation sets. What to show and when is the game's (the core's NoolithHands); this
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

	/** A frame: shows what the game's hands hold, starts their new motion, keeps the placing for the screen's shape. */
	void Sync(FNoolithScriptEngine& Engine);

	/** Hides the models (a level change, the main menu). */
	void Hide();

	/** The weapon fired this frame: the muzzle's flame and smoke, the shells, the flash of light. */
	void ShowShot(const FNoolithWeaponFrame& Frame);

	/** Where the barrel's end is (the hud item's fire bone and point), else in front of the camera. */
	FVector GetFirePoint() const;

	bool IsShowing() const { return bShowing; }

private:
	bool LoadItem(const FString& HandsVisual);
	void Place(bool bWide);
	/** Plays a motion on the hands and the item; how long it runs (0: the models have none). */
	float PlayMotion(const FString& Motion, bool bLoops);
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

	FNoolithHudItem Loaded; // the item whose models are on
	bool bLoaded = false;
	FString HandsModel;                                 // the hands model loaded (empty: none yet)
	bool bHandsLoadFailed = false;
	bool bShowing = false;
	bool bWideShown = false;
	int32 PlayedSerial = -1;
	FRandomStream Random;
};
