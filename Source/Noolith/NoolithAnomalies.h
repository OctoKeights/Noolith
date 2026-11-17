#pragma once

#include "CoreMinimal.h"
#include "Components/PrimitiveComponent.h"
#include "GameFramework/Actor.h"
#include "NoolithParticles.h"
#include "Subsystems/WorldSubsystem.h"

#include "noolith.h"

#include <memory>

#include "NoolithAnomalies.generated.h"

class ANoolithAnimatedModel;
class ANoolithCharacter;
class UAudioComponent;
class UPointLightComponent;

/** One of a level's anomalies (level.spawn), before it's placed. */
struct FNoolithLevelZone
{
	FString Section; // "zone_mine_electric_weak"
	std::shared_ptr<NoolithZone> Zone; // the core's zone, read from its spawn state
	FTransform Where;                  // Unreal
	FString Visual;                    // a visual zone's model as the game names it
	FString Model;                     // and converted ("meshes/dynamics/anomaly/topolinypuh"), found by the level
};

/**
 * A level.spawn object as an anomaly (noolith_zone_new): false if its section isn't a zone the
 * game can use. State and Version are the spawn object's, Angles its o_Angle; Out.Model is left
 * for the caller to find from Out.Visual.
 */
NOOLITH_API bool NoolithMakeLevelZone(const NoolithIni* Ini, const FString& Section, NoolithStr State, uint16 Version,
	const FTransform& Where, const float Angles[3], FNoolithLevelZone& Out);

/**
 * An anomaly in the level (X-Ray's CCustomZone object): the core's zone (NoolithZone)
 * and how it looks: its idle particles, sound and light while it's on, the flash of its blowouts, a
 * visual zone's model.
 */
UCLASS()
class NOOLITH_API ANoolithZone : public AActor
{
	GENERATED_BODY()

public:
	ANoolithZone();

	bool Setup(const FNoolithLevelZone& Spawn);
	const NoolithZone* GetZone() const { return Zone.get(); }
	const FString& GetSection() const { return Section; }

	/** Its idle look (particles, sound, light; a campfire's embers when it's out) following whether it's on. */
	void ShowIdle();
	/** This frame's lights: the blowout's flash, the idle light in its light animation's colour (lanims.xr). */
	void UpdateLights(const NoolithLightAnimations* Library);
	/** A visual zone's model plays a cycle. */
	void PlayAnimation(const FString& Name);

	virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;

private:
	void StopIdle();

	std::shared_ptr<NoolithZone> Zone;
	FString Section;

	UPROPERTY(Transient)
	TObjectPtr<USceneComponent> Root;
	UPROPERTY(Transient)
	TObjectPtr<ANoolithParticles> IdleParticles;
	UPROPERTY(Transient)
	TObjectPtr<UAudioComponent> IdleSound;
	UPROPERTY(Transient)
	TObjectPtr<UPointLightComponent> IdleLight;
	UPROPERTY(Transient)
	TObjectPtr<UPointLightComponent> BlowoutLight;
	UPROPERTY(Transient)
	TObjectPtr<ANoolithAnimatedModel> Model;

	/** What the idle look shows now: 1 on, 0 a campfire's embers, -1 nothing. */
	int32 IdleShown = -2;
	int32 IdleAnimation = INDEX_NONE; // in lanims.xr
	bool bIdleAnimationLooked = false;
};

/**
 * The anomalies of the level (from level.spawn): each frame what is near each one (the player,
 * people and monsters, bodies and items with a skeleton) goes to its zone, and what the zone does
 * comes back here to be applied: hits (the player's through the game's actor, the others' health),
 * pulls and lifts, particles and sounds, artefacts thrown out, gravity off.
 */
UCLASS()
class NOOLITH_API UNoolithAnomalySubsystem : public UTickableWorldSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithAnomalySubsystem* Get(const UWorld* World);

	virtual void Tick(float DeltaTime) override;
	virtual TStatId GetStatId() const override;
	virtual bool DoesSupportWorldType(const EWorldType::Type WorldType) const override;
	virtual void Deinitialize() override;

	/** A level's anomalies: placed. */
	void AddLevelZones(TArray<FNoolithLevelZone> Spawns);
	/** The level goes: its anomalies with it. */
	void ClearLevel();

private:
	struct FCandidate
	{
		TWeakObjectPtr<AActor> Actor;
		TWeakObjectPtr<UPrimitiveComponent> Body; // what's pushed (none for the player)
		NoolithZoneObject Object = {};
	};
	struct FLift
	{
		FVector Target = FVector::ZeroVector;
		float Speed = 100.0f; // cm/s
		double Until = 0.0;
	};

	void Gather(ANoolithCharacter* Player);
	void Apply(ANoolithZone* Zone, const NoolithZoneFrame& Out, ANoolithCharacter* Player, float DeltaTime);
	void UpdateLifts(float DeltaTime);
	void PushBody(UPrimitiveComponent* Body, const FVector& Direction, float Impulse, float Mass);
	const FCandidate* Find(uint32 Id) const;

	UPROPERTY(Transient)
	TArray<TObjectPtr<ANoolithZone>> Zones;

	/** Bodies and creatures in the level (looked for every half second). */
	TArray<TWeakObjectPtr<AActor>> Bodies;
	float BodiesTimer = 0.0f;
	/** This frame's candidates, by their zone object id. */
	TArray<FCandidate> Candidates;
	TMap<uint32, int32> CandidateIndex;
	TArray<NoolithZoneObject> Nearby;

	TMap<FString, TWeakObjectPtr<ANoolithParticles>> ObjectParticles; // "<zone>:<object>:<effect>"
	TMap<uint32, FLift> Lifts;
	TSet<uint32> NoGravity;
	std::unique_ptr<NoolithLightAnimations, decltype(&noolith_light_animations_free)> LightAnimations{nullptr, &noolith_light_animations_free};
	bool bLightAnimationsLooked = false;
};
