#pragma once

#include "CoreMinimal.h"
#include "Components/ActorComponent.h"
#include "Subsystems/WorldSubsystem.h"

#include "NoolithData/Game/Combat.h"
#include "NoolithData/Game/Weapon.h"

#include <memory>

#include "NoolithCombat.generated.h"

class ANoolithAnimatedModel;
class UCapsuleComponent;
class USkeletalMeshComponent;

namespace noolith
{
class Ini;
struct GameMaterial;
} // namespace noolith

/**
 * The health of something alive that isn't the player (a stalker, a monster): X-Ray's
 * CEntityCondition (NoolithData/Game/Combat.h) from its spawn section's condition, immunities and
 * damage (the bones' hit scales). Hits come from the bullets subsystem; when it dies its model plays
 * its death and stops standing in the way.
 */
UCLASS(ClassGroup = Noolith)
class NOOLITH_API UNoolithHealthComponent : public UActorComponent
{
	GENERATED_BODY()

public:
	UNoolithHealthComponent();

	/**
	 * Gives a person's or monster's model its condition (from its spawn section in the game's
	 * system.ltx) and a body that bullets hit. Returns the component, or nullptr without a section.
	 */
	static UNoolithHealthComponent* AddTo(ANoolithAnimatedModel* Model, const FString& Section, const noolith::Ini* Ini);

	/** A hit on the bone (X-Ray's name, "" for none). True if it died of it. */
	bool ApplyHit(const noolith::game::Hit& Hit);
	bool IsDead() const { return bDead; }
	float GetHealth() const { return Condition.health; }
	const FString& GetSection() const { return Section; }
	/** The game material its body is made of, for bullets and impacts ("creatures\\human", "creatures\\medium"). */
	const FString& GetBodyMaterial() const { return BodyMaterial; }

	/** The bone (X-Ray's name, lower case) nearest a point on the body. */
	FString BoneAt(const FVector& Point) const;

	/** Dead from the start (a body the game places dead): no one killed it, OnDied isn't called. */
	void SetDead();
	/** Called once when it dies of a hit, with its killer (the last hitter's object id; 0xFFFF: none). */
	TFunction<void(uint32 Killer)> OnDied;

	virtual void TickComponent(float DeltaTime, ELevelTick TickType, FActorComponentTickFunction* ThisTickFunction) override;

private:
	void Die(bool bNotify = true);

	noolith::game::EntityCondition Condition;
	noolith::game::BoneProtections BoneArmor;
	bool bHasBoneArmor = false;
	FString Section;
	FString BodyMaterial;
	float TimeFactor = 10.0f;
	bool bDead = false;
};

/**
 * Bullets in flight (X-Ray's CBulletManager, the flight and the hits from NoolithData/Game/Weapon.h):
 * each frame every bullet flies its stretch, traced against the world. A hit on the level finds its
 * game material (going through or bouncing off as the material lets it), plays the material pair's
 * impact particles and sound, pushes what's loose, hurts what's alive (the bone nearest the hit), and
 * the player when the hit probability lets it. Console: noolith.BulletImpulseScale.
 */
UCLASS()
class NOOLITH_API UNoolithBulletSubsystem : public UTickableWorldSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithBulletSubsystem* Get(const UWorld* World);

	virtual void Tick(float DeltaTime) override;
	virtual TStatId GetStatId() const override;
	virtual bool DoesSupportWorldType(const EWorldType::Type WorldType) const override;
	virtual void Deinitialize() override;

	/** Shots leaving a weapon (X-Ray space); Shooter isn't hit by its own bullets. */
	void Fire(const TArray<noolith::game::Shot>& Shots, AActor* Shooter, const noolith::game::BallisticsConfig& Config);
	int32 NumBullets() const { return Flights.Num(); }

private:
	struct FFlight
	{
		std::shared_ptr<noolith::game::Bullet> Bullet;
		TWeakObjectPtr<AActor> Shooter;
		TArray<TWeakObjectPtr<AActor>> Ignored; // the player when the hit probability let a bullet pass
	};
	/** A stretch of a bullet's flight; false when it's done. */
	bool Step(FFlight& Flight, float DeltaTime);
	/** The level material a hit is on (index into gamemtl.xr), or INDEX_NONE. */
	int32 MaterialOf(const FHitResult& Hit) const;
	void PlayImpact(const FVector& Point, const FVector& Normal, int32 MaterialIndex);

	TArray<FFlight> Flights;
	int32 BulletMaterial = INDEX_NONE; // "objects\\bullet"
	bool bBulletMaterialLooked = false;
};
