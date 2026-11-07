#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "NoolithLamp.generated.h"

class UPointLightComponent;

/** A lamp as stored in the level file (X-Ray's Flight, converted to Unreal space). */
USTRUCT(BlueprintType)
struct FNoolithLampData
{
	GENERATED_BODY()

	/** Position of the light in the level index (level.json "lights"). */
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Noolith|X-Ray")
	int32 Index = INDEX_NONE;

	/** X-Ray light controller (light group) id; -1 if the level was converted before it was kept. */
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Noolith|X-Ray")
	int32 Controller = INDEX_NONE;

	/** Linear RGB as in the game ("diffuse"); can be brighter than 1. */
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Noolith|X-Ray")
	FLinearColor Color = FLinearColor::White;

	/** Unreal space, cm. */
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Noolith|X-Ray")
	FVector Position = FVector::ZeroVector;

	/** Range, cm: the light fades to zero here. */
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Noolith|X-Ray")
	float Range = 0.0f;
};

/**
 * One of a level's lamps, rebuilt as an Unreal light with the game's characteristics:
 *  - point light (X-Ray treats every static level light as a point light);
 *  - colour from the game, brightness above 1 moved into the intensity;
 *  - X-Ray's falloff, saturate(1 - d^2 / range^2), which is Unreal's non-inverse-squared falloff
 *    with exponent 1 and the attenuation radius set to the range;
 *  - specular at 0.2 of the diffuse, as the game sets it;
 *  - shadows on (the game's DX9+ renderers shadow static lights);
 *  - drawn only as far away as X-Ray draws it (its screen-size light LOD, noolith.LampFade).
 * Movable, so it can be switched, dimmed or animated at runtime (scripts, A-Life, blowouts).
 * The game's own values stay on the actor (Data) for whatever drives it later.
 */
UCLASS(meta = (DisplayName = "Noolith Lamp"))
class NOOLITH_API ANoolithLamp : public AActor
{
	GENERATED_BODY()

public:
	ANoolithLamp();

	/** Sets the lamp up from the game's data. */
	void Setup(const FNoolithLampData& InData);

	UFUNCTION(BlueprintCallable, Category = "Noolith")
	void SetLampOn(bool bOn);

	UFUNCTION(BlueprintPure, Category = "Noolith")
	bool IsLampOn() const { return bOn; }

	/** Multiplier on the game's brightness (1 = as in the game), for dimming and flicker. */
	UFUNCTION(BlueprintCallable, Category = "Noolith")
	void SetBrightnessScale(float Scale);

	UFUNCTION(BlueprintPure, Category = "Noolith")
	FNoolithLampData GetLampData() const { return Data; }

	UFUNCTION(BlueprintPure, Category = "Noolith")
	UPointLightComponent* GetLight() const { return Light; }

	/** Re-applies the data with the current console settings (noolith.LampIntensity, noolith.LampShadows). */
	void Refresh();

private:
	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<UPointLightComponent> Light;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	FNoolithLampData Data;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	float BrightnessScale = 1.0f;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	bool bOn = true;
};
