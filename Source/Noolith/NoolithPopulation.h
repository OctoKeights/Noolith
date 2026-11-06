#pragma once

#include "CoreMinimal.h"

/**
 * A game's configuration (config\system.ltx and everything it #includes, wildcards too), with
 * section inheritance ([name]:parent1,parent2) as X-Ray's CInifile reads it, plus the character
 * descriptions (gameplay\character_desc_*.xml, npc_profile.xml) that give stalkers their models.
 * Loaded once per converted game (Get).
 */
class NOOLITH_API FNoolithGameConfig
{
public:
	/** The game's configuration; nullptr if it has no converted configs. Cached per data folder. */
	static TSharedPtr<const FNoolithGameConfig> Get(const FString& DataDir);

	bool HasSection(const FString& Section) const;
	/** A value, inherited from parents if the section doesn't have it. */
	bool Value(const FString& Section, const FString& Key, FString& Out) const;
	/** The section's own lines in order, duplicates kept (simulation.ltx lists keys more than once). */
	const TArray<TPair<FString, FString>>* Lines(const FString& Section) const;

	/** The model of a character profile (character_profile = ... in a stalker's section). */
	FString ProfileVisual(const FString& Profile, uint32 Pick) const;

	FString ConfigDir;

private:
	struct FSection
	{
		TArray<TPair<FString, FString>> Lines;
		TMap<FString, FString> Own;
		TArray<FString> Parents;
	};
	void LoadLtx(const FString& File, int32 Depth);
	void LoadCharacters();

	TMap<FString, FSection> Sections;
	TMap<FString, FString> SpecificVisual;          // specific_character id -> visual
	TMap<FString, TArray<FString>> SpecificByClass; // class -> specific_character ids
	TMap<FString, FString> ProfileClass;            // npc_profile character id -> class
};

/** The parts of all.spawn the level needs: A-Life objects, patrol paths and the game graph's levels. */
struct NOOLITH_API FNoolithAllSpawn
{
	struct FObject
	{
		FString Section, Name;
		FVector Position = FVector::ZeroVector; // Unreal space, cm
		FVector Angles = FVector::ZeroVector;   // X-Ray (radians)
		FTransform Transform;
		uint16 Parent = 0xFFFF;
		uint16 GraphVertex = 0xFFFF;
		TArray<FString> Strings; // zero-terminated strings in the entity's state (its model, ...)
	};
	struct FPatrolPoint
	{
		FVector Position = FVector::ZeroVector; // Unreal space, cm
		uint16 GraphVertex = 0xFFFF;
	};

	TArray<FObject> Objects;
	TMap<FString, TArray<FPatrolPoint>> Patrols;
	TArray<uint8> VertexLevel;    // game graph vertex -> level id
	TMap<uint8, FString> Levels;  // level id -> name

	/** Cached per data folder; nullptr without spawns\all.spawn. */
	static TSharedPtr<const FNoolithAllSpawn> Get(const FString& DataDir);

	FString LevelOf(uint16 GraphVertex) const;

private:
	bool Load(const FString& DataDir);
};

/** Something with a model to stand in the level: a stalker, trader or monster, at its start. */
struct FNoolithPlacement
{
	FString Name;     // its squad or object name
	FString Model;    // "actors\\stalker_neutral\\stalker_neutral_3_face_1"
	FTransform Where; // on the AI's spot (the ground is found by the caller)
};

/**
 * The people and monsters of a level when a game starts:
 *  - Call of Pripyat: its simulation start positions ([start_position_<level>] in
 *    misc\simulation.ltx, sim_board:fill_start_position): each squad (squad_descr*.ltx) at its
 *    spawn point (a patrol path) or its smart terrain, each member's model from its spawn section
 *    (a monster's visual, a stalker's character profile);
 *  - Shadow of Chernobyl and Clear Sky: the creatures all.spawn puts on the level.
 * Where the game would choose at random (a squad's npc_random, a profile's characters) a fixed
 * choice is made, so they're the same each time.
 */
NOOLITH_API TArray<FNoolithPlacement> NoolithLevelPopulation(const FString& DataDir, const FString& Level);
