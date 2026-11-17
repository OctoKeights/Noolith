#pragma once

#include "CoreMinimal.h"
#include "NoolithPhysics.h"
#include "Subsystems/WorldSubsystem.h"

#include "NoolithItems.generated.h"

class ANoolithCharacter;
class FNoolithScriptEngine;

/** One of a level's own items (level.spawn), before it's placed. */
struct FNoolithLevelItem
{
	FString Section;  // "medkit", "wpn_pm", "ammo_9x18_fmj"
	FString Model;    // "meshes/dynamics/equipments/medkit" (the converted model)
	FTransform Where;
	FString SpawnKey; // "zaton:1234": once taken, it stays taken
};

/** An inventory item lying in the world (X-Ray's CInventoryItemObject without a parent): its model with physics. */
UCLASS()
class NOOLITH_API ANoolithItem : public ANoolithPhysicObject
{
	GENERATED_BODY()

public:
	/** The item's id in the game's world (the levels' items, FNoolithScriptEngine::GetWorldItems). */
	uint32 ItemId = 0;
	FString Section;
};

/**
 * Items lying in the levels (NoolithData/Game/World.h, kept by the game with the player): a level's
 * own items from level.spawn (unless the player took them before), the items the player threw out,
 * each with its model and physics; the one the player looks at shows on the HUD and the use key
 * picks it up (X-Ray's COD pick-up mode).
 */
UCLASS()
class NOOLITH_API UNoolithItemSubsystem : public UTickableWorldSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithItemSubsystem* Get(const UWorld* World);

	virtual void Tick(float DeltaTime) override;
	virtual TStatId GetStatId() const override;
	virtual bool DoesSupportWorldType(const EWorldType::Type WorldType) const override;
	virtual void Deinitialize() override;

	/** A level's own items (from its level.spawn) and the ones dropped there before: into the game's world and placed. */
	void AddLevelItems(const FString& Level, TArray<FNoolithLevelItem> Items);
	/** An item of the game's world (one just dropped) placed where it is. */
	void SpawnWorldItem(uint32 Id);
	/** A new item (an artefact an anomaly threw out): into the game's world at Where, thrown (Impulse: kg m/s). */
	ANoolithItem* ThrowOut(const FString& Section, const FVector& Where, const FVector& Impulse);
	/** The level goes: its item actors with it (the game's world keeps the items). */
	void ClearLevel();

	/** The item the player looks at (the HUD's icon) and the use key picking it up. */
	void UpdatePickup(FNoolithScriptEngine* Engine, ANoolithCharacter* Player, const FVector& Eye, const FVector& Direction);

private:
	ANoolithItem* Spawn(uint32 Id, const FString& Section, const FString& Model, const FTransform& Where, bool bAwake);
	/** The converted model of an item's section (its visual). */
	FString ModelOf(const FString& Section) const;
	void RegisterPending(FNoolithScriptEngine* Engine);

	TMap<uint32, TWeakObjectPtr<ANoolithItem>> Actors;
	FString PendingLevel;
	TArray<FNoolithLevelItem> PendingItems;
	bool bPending = false;
	float SyncTimer = 0.0f;
};
