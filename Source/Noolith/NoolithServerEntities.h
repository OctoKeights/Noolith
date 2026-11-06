#pragma once

#include "CoreMinimal.h"

/**
 * X-Ray's server entities (xrServerEntities: the CSE_* classes), read from the state data of a
 * spawn packet as their STATE_Read does, for the spawn's packet version. The start of the
 * xrServerEntities port: classes are added here as the game logic needs them.
 */

/** Byte reader for an entity's state (X-Ray's NET_Packet r_* calls). Reading past the end clears bOk. */
struct FNoolithStateReader
{
	const uint8* Data = nullptr;
	int64 Size = 0;
	int64 Pos = 0;
	bool bOk = true;

	FNoolithStateReader(const uint8* InData, int64 InSize) : Data(InData), Size(InSize) {}

	template <typename T>
	T Get()
	{
		T Value{};
		if (Pos + static_cast<int64>(sizeof(T)) > Size)
		{
			bOk = false;
			Pos = Size;
			return Value;
		}
		FMemory::Memcpy(&Value, Data + Pos, sizeof(T));
		Pos += sizeof(T);
		return Value;
	}
	FString StringZ();
	void Skip(int64 Bytes);
};

/** CSE_ALifeObject: what every A-Life object has. */
struct FNoolithALifeObjectState
{
	uint16 GraphId = 0xFFFF;
	float Distance = 0.0f;
	uint32 NodeId = 0xFFFFFFFF;
	uint32 Flags = 0;
	FString CustomData; // the spawn's ini text (logic sections and so on)
	uint32 StoryId = 0xFFFFFFFF;
	uint32 SpawnStoryId = 0xFFFFFFFF;
};

/** CSE_ALifeObjectPhysic (physic_object, doors, physic_destroyable_object). */
struct FNoolithPhysicObjectState
{
	enum EType : uint32 { Box = 0, FixedChain = 1, FreeChain = 2, Skeleton = 3 }; // EPOType
	enum : uint8 { Active = 1 << 0, SpawnCopy = 1 << 1, SavedData = 1 << 2 };    // CSE_PHSkeleton flags

	FNoolithALifeObjectState Object;
	FString Visual;
	FString StartupAnimation;
	uint8 SkeletonFlags = 0;
	uint32 Type = Skeleton;
	float Mass = 10.0f;
	FString FixedBones; // comma-separated bone names fixed to the world (a door's frame, a lamp's hook)
};

/** CSE_ALifeObjectHangingLamp: a lamp with a light on one of its bones, often on a chain or cable. */
struct FNoolithHangingLampState
{
	enum : uint16 { Physic = 1 << 0, CastShadow = 1 << 1, R1 = 1 << 2, R2 = 1 << 3, TypeSpot = 1 << 4, PointAmbient = 1 << 5 };

	FNoolithALifeObjectState Object;
	FString Visual;
	FString StartupAnimation;
	uint8 SkeletonFlags = 0;
	uint32 Color = 0xFFFFFFFF; // D3DCOLOR (ARGB)
	float Brightness = 1.0f;
	FString ColorAnimator;     // a light animation from lanims.xr
	float Range = 10.0f;       // metres
	uint16 Flags = 0;
	FString FixedBones;
	float Health = 1.0f;
	float VirtualSize = 0.0f;
	float AmbientRadius = 0.0f, AmbientPower = 0.0f;
	FString AmbientTexture, LightTexture;
	FString LightMainBone, LightAmbientBone;
	float SpotConeAngle = 0.0f; // radians, the whole cone
	FString GlowTexture;
	float GlowRadius = 0.0f;
	float VolumetricQuality = 1.0f, VolumetricIntensity = 1.0f, VolumetricDistance = 1.0f;

	/** The light colour times its brightness, linear. */
	FLinearColor LightColor() const;
};

NOOLITH_API bool NoolithReadALifeObjectState(FNoolithStateReader& R, uint16 Version, FNoolithALifeObjectState& Out);

/** False if the state can't be read (an unknown layout, or saved physics data it can't skip). */
NOOLITH_API bool NoolithReadPhysicObjectState(const uint8* State, int64 Size, uint16 Version, FNoolithPhysicObjectState& Out);
NOOLITH_API bool NoolithReadHangingLampState(const uint8* State, int64 Size, uint16 Version, FNoolithHangingLampState& Out);

/** The entity class a section's "class" names, as far as the physics needs to know. */
enum class ENoolithEntityKind : uint8
{
	Other,
	PhysicObject, // O_PHYSIC, P_DSTRBL and their script versions (O_PHYS_S, O_DSTR_S)
	HangingLamp,  // O_HLAMP, SO_HLAMP
};
NOOLITH_API ENoolithEntityKind NoolithEntityKind(const FString& ClassName);
