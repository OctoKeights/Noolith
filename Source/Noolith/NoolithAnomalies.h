#pragma once

#include "CoreMinimal.h"
#include "Components/PrimitiveComponent.h"
#include "GameFramework/Actor.h"
#include "NoolithParticles.h"
#include "Subsystems/WorldSubsystem.h"

#include "NoolithData/Game/Anomaly.h"

#include <memory>

#include "NoolithAnomalies.generated.h"

class ANoolithAnimatedModel;
class ANoolithCharacter;
class UAudioComponent;
class UPointLightComponent;

namespace noolith
{
class Ini;
class LightAnimationLibrary;
struct LightAnimation;
}

/** One of a level's anomalies (level.spawn), before it's placed. */
struct FNoolithLevelZone
{
	FString Section; // "zone_mine_electric_weak"
	noolith::game::ZoneKind Kind = noolith::game::ZoneKind::Custom;
	noolith::game::ZoneSpawnState State;
	FTransform Where;                   // Unreal
	float Angles[3] = {0.0f, 0.0f, 0.0f}; // X-Ray o_Angle
	FString Model;                      // a visual zone's converted model ("meshes/dynamics/anomaly/topolinypuh")
};

/**
 * An anomaly in the level (X-Ray's CCustomZone object): the library's zone (NoolithData/Game/Anomaly.h)
 * and how it looks: its idle particles, sound and light while it's on, the flash of its blowouts, a
 * visual zone's model.
 */
UCLASS()
class NOOLITH_API ANoolithZone : public AActor
{
	GENERATED_BODY()

public:
	ANoolithZone();

	bool Setup(const FNoolithLevelZone& Spawn, const noolith::Ini& Ini);
	noolith::game::Zone& GetZone() { return Zone; }
	const noolith::game::Zone& GetZone() const { return Zone; }
	const FString& GetSection() const { return Section; }

	/** Its idle look (particles, sound, light; a campfire's embers when it's out) following whether it's on. */
	void ShowIdle();
	/** This frame's lights: the blowout's flash, the idle light in its light animation's colour (lanims.xr). */
	void UpdateLights(const noolith::LightAnimationLibrary* Library);
	/** A visual zone's model plays a cycle. */
	void PlayAnimation(const FString& Name);

	virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;

private:
	void StopIdle();

	noolith::game::Zone Zone;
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
	const noolith::LightAnimation* IdleAnimation = nullptr;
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
		noolith::game::ZoneObject Object;
	};
	struct FLift
	{
		FVector Target = FVector::ZeroVector;
		float Speed = 100.0f; // cm/s
		double Until = 0.0;
	};

	void Gather(ANoolithCharacter* Player);
	void Apply(ANoolithZone* Zone, const noolith::game::ZoneFrame& Frame, ANoolithCharacter* Player, float DeltaTime);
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
	std::vector<noolith::game::ZoneObject> Nearby;
	noolith::game::ZoneFrame Frame;

	TMap<FString, TWeakObjectPtr<ANoolithParticles>> ObjectParticles; // "<zone>:<object>:<effect>"
	TMap<uint32, FLift> Lifts;
	TSet<uint32> NoGravity;
	std::shared_ptr<noolith::LightAnimationLibrary> LightAnimations;
	bool bLightAnimationsLooked = false;
};
