#pragma once

#include "CoreMinimal.h"
#include "Animation/AnimInstance.h"
#include "Animation/AnimInstanceProxy.h"
#include "GameFramework/Actor.h"
#include "Subsystems/GameInstanceSubsystem.h"

#include "NoolithSkeletal.generated.h"

class UCapsuleComponent;
class UMaterialInterface;
class USkeletalMesh;
class USkeletalMeshComponent;
struct FNoolithMeshData;

/**
 * Builds a USkeletalMesh (with its USkeleton) from a converted skinned model at runtime, so it also
 * works in packaged builds: bones from the .nmesh bind pose, up to four weights per vertex, one
 * material slot per section. Returns nullptr and fills OutError on failure.
 */
struct NOOLITH_API FNoolithSkeletalMeshBuilder
{
	static USkeletalMesh* Build(const FNoolithMeshData& Mesh, const TArray<UMaterialInterface*>& SectionMaterials,
		const FString& DebugName, UObject* Outer, FString& OutError);
};

/** One motion of an X-Ray animation set (CMotionDef + its keys), from a .nanim file. */
struct FNoolithMotion
{
	enum : uint32
	{
		Fx = 1u << 0,        // esmFX: added on top, on one bone
		StopAtEnd = 1u << 1, // esmStopAtEnd: holds its last frame
		NoMix = 1u << 2,     // esmNoMix: replaces what plays on its partition at once
		SyncPart = 1u << 3,
		RootMover = 1u << 5, // esmRootMover: moves the object along with its root bone
		Idle = 1u << 6,
	};

	FString Name;
	int32 Frames = 0;
	uint32 Flags = 0;
	uint16 PartOrBone = 0xFFFF; // the partition it plays on (0xFFFF: all); an FX motion: its bone
	float Speed = 1.0f, Power = 1.0f, Accrue = 2.0f, Falloff = 2.0f;
	TArray<TArray<FQuat4f>> Rotations;    // per track: 1 key (constant) or one per frame; bone-local
	TArray<TArray<FVector3f>> Translations;

	bool Loops() const { return (Flags & StopAtEnd) == 0; }
	float Length() const; // seconds (CMotion::GetLength: frames / 30)
};

/** A partition of the skeleton (X-Ray's legs, torso, head...): motions play on one at a time. */
struct FNoolithAnimPart
{
	FString Name;
	TArray<int32> Tracks;
};

/** An X-Ray animation set (.omf, or the motions inside a model), converted to .nanim. */
struct NOOLITH_API FNoolithAnimSet
{
	float Fps = 30.0f;
	TArray<FString> Tracks; // bone names, lower case
	TArray<FNoolithAnimPart> Parts; // (empty in .nanim files from before version 2)
	TArray<FNoolithMotion> Motions;
	TMap<FString, int32> MotionIndex; // lower-case name -> index

	bool Load(const FString& File, FString& OutError);
	int32 Find(const FString& Name) const;
	/** Track's bone-local transform at Time (s) into the motion: keys interpolated, looping or held. */
	FTransform Sample(int32 Motion, int32 Track, float Time) const;
};

/**
 * One motion playing (X-Ray's CBlend). A cycle plays on one partition: its weight rises at its
 * accrue rate to 1 and falls at the falloff rate once another motion takes the partition over.
 * An FX plays on one bone and everything below it, mixed in with the cycles there: its weight
 * rises to its power and at once falls again.
 */
struct FNoolithBlend
{
	enum EState : uint8 { Accrue, Falloff };

	TSharedPtr<const FNoolithAnimSet> Set;
	TSharedPtr<const TArray<int32>> Tracks;  // per mesh bone: the set's track, or INDEX_NONE
	TSharedPtr<const TArray<bool>> FxBones;  // an FX: the mesh bones it plays on
	int32 Motion = INDEX_NONE;
	int32 Part = 0;                          // a cycle's partition (INDEX_NONE for an FX)
	int32 Id = 0;
	float Time = 0.0f, TimeTotal = 0.0f;
	float Amount = 0.0f;
	float AccrueRate = 2.0f, FalloffRate = 2.0f, Power = 1.0f, Speed = 1.0f;
	bool bStopAtEnd = false;
	bool bAtEnd = false;
	EState State = Accrue;

	bool IsFx() const { return FxBones.IsValid(); }
	/** CBlend::update_time: true once a stop-at-end motion has reached its end. */
	bool UpdateTime(float Dt);
};

/**
 * Mixes the blends on each bone's partition as X-Ray does (MixInterlerp). The anim instance copies
 * its blends in at the end of each update (UNoolithAnimInstance::SyncProxy).
 */
USTRUCT()
struct FNoolithAnimInstanceProxy : public FAnimInstanceProxy
{
	GENERATED_BODY()

	FNoolithAnimInstanceProxy() = default;
	explicit FNoolithAnimInstanceProxy(UAnimInstance* InInstance) : FAnimInstanceProxy(InInstance) {}

	virtual bool Evaluate(FPoseContext& Output) override;

	TArray<FNoolithBlend> Blends;
	TSharedPtr<const TArray<int32>> BoneParts; // per mesh bone: its partition
	bool bRootIdentity = false; // the object moves with the root bone instead (root motion)
};

/**
 * Plays X-Ray motions on a skeletal mesh as CKinematicsAnimated does: each motion on its
 * partition (a stalker's legs, torso and head play different motions at once), a new motion on a
 * partition fading in while the ones before fade out (unless it's marked not to mix).
 */
UCLASS(Transient, NotBlueprintable)
class NOOLITH_API UNoolithAnimInstance : public UAnimInstance
{
	GENERATED_BODY()

public:
	/** Plays a motion (by name, case-insensitive) on its partition (or all). False if no set has it. */
	bool Play(const FString& MotionName);

	/** The sets the model can play, in X-Ray's order (its references, or its own motions); the last set with a name wins. */
	void SetAnimSets(const TArray<TSharedPtr<const FNoolithAnimSet>>& InSets);

	const TArray<TSharedPtr<const FNoolithAnimSet>>& GetAnimSets() const { return Sets; }
	int32 NumParts() const { return PartCount; }
	/** The newest motion playing on a partition. */
	FString GetMotionName(int32 Part = 0) const;

	/** How long a motion runs once at its speed (seconds), or a negative number when no set has it. */
	float MotionLength(const FString& MotionName) const;

	/** True while a root mover motion carries the object along (animation_movement_controller). */
	bool IsRootMoving() const { return RootBlendId != 0; }

protected:
	virtual void NativeUpdateAnimation(float DeltaSeconds) override;
	virtual FAnimInstanceProxy* CreateAnimInstanceProxy() override;
	virtual void DestroyAnimInstanceProxy(FAnimInstanceProxy* InProxy) override;

private:
	friend struct FNoolithAnimInstanceProxy;
	TSharedPtr<const TArray<int32>> TracksFor(const FNoolithAnimSet& Set);
	int32 PlayOnPart(const TSharedPtr<const FNoolithAnimSet>& Set, int32 Motion, int32 Part);
	void PlayFx(const TSharedPtr<const FNoolithAnimSet>& Set, int32 Motion);
	void UpdateRootMotion();
	void EndRootMotion();
	/** Hands this frame's blends to the proxy that evaluates the pose. */
	void SyncProxy();

	TArray<TSharedPtr<const FNoolithAnimSet>> Sets;
	TMap<const FNoolithAnimSet*, TSharedPtr<const TArray<int32>>> TrackMaps;
	TSharedPtr<const TArray<int32>> BoneParts;
	TArray<FNoolithBlend> Blends;
	int32 PartCount = 1;
	int32 NextBlendId = 1;

	// Root motion: the blend carrying the object, and where the object was when it started.
	int32 RootBlendId = 0;
	FTransform RootStart;
	// The mesh's visibility tick option while a root mover forces it to tick off screen.
	uint8 SavedTickOption = 0;
	bool bTickOptionSaved = false;
};

/**
 * Converted skeletal models and animation sets, loaded once per game: models.json gives each
 * model's motion references ("actors\\stalker_animation, ...", OGF_S_MOTION_REFS), which name
 * .nanim files; a model with motions of its own has a .nanim beside it.
 */
UCLASS()
class NOOLITH_API UNoolithSkeletalSubsystem : public UGameInstanceSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithSkeletalSubsystem* Get(const UObject* WorldContext);

	/** "meshes/actors/stalker_bandit/stalker_bandit_1" (or a game path) -> skeletal mesh; cached. */
	USkeletalMesh* LoadSkeletalMesh(const FString& Model, FString& OutError);

	/** The animation sets a model plays (its own motions first, then its references). */
	TArray<TSharedPtr<const FNoolithAnimSet>> LoadAnimSets(const FString& Model);

	/** True if the model is skinned and has motions to play. */
	bool IsAnimated(const FString& Model);

	void ClearCache();

	static FString ModelKey(const FString& GamePath);

private:
	struct FModelInfo
	{
		bool bSkinned = false;
		FString MotionRefs;
	};
	const FModelInfo* FindModel(const FString& Model);
	TSharedPtr<const FNoolithAnimSet> LoadSet(const FString& Key);

	FString IndexFor; // game data folder the index was read from
	TMap<FString, FModelInfo> Models;
	TSet<FString> AnimSetKeys;
	TMap<FString, TSharedPtr<const FNoolithAnimSet>> SetCache;

	UPROPERTY(Transient)
	TMap<FString, TObjectPtr<USkeletalMesh>> MeshCache;
};

/**
 * A skinned game model placed in the level, animated: a stalker, a monster, an animated prop. Plays
 * an idle motion until told otherwise (later: by the game logic). Console: noolith.SpawnCharacter.
 */
UCLASS()
class NOOLITH_API ANoolithAnimatedModel : public AActor
{
	GENERATED_BODY()

public:
	ANoolithAnimatedModel();

	/** Loads the model and starts Motion (or its idle when empty). False if it can't be built. */
	bool Setup(const FString& Model, const FString& Motion = FString());

	bool PlayMotion(const FString& Motion);
	USkeletalMeshComponent* GetMesh() const { return Mesh; }

	/** Starts the idle X-Ray's characters and monsters stand in, on every partition. */
	void PlayIdle();

	/** Plays a death (a motion named for dying), holding its last frame. False if the model has none. */
	bool PlayDeath();

	/**
	 * Walks or runs on the spot (the caller moves the actor): a stalker's legs norm_walk_fwd_0 or
	 * norm_run_fwd_0 with the torso's norm_torso_0_walk_0 or _run_0, a monster's stand_walk_fwd_0 or
	 * stand_run_fwd_0, else the first motion walking or running forward. False if the model has none.
	 */
	bool PlayMove(bool bRun);

	/**
	 * A body bullets hit and the player bumps into (a capsule around the model), for people and
	 * monsters; a dead one is still hit but no longer stands in the way. Off by default (props).
	 */
	void EnableHitBody(bool bAlive);

	/** The idle for a partition among the sets' motions (empty if none). */
	static FString PickIdle(const TArray<TSharedPtr<const FNoolithAnimSet>>& Sets, int32 Part);

private:
	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<USkeletalMeshComponent> Mesh;

	UPROPERTY(Transient)
	TObjectPtr<UCapsuleComponent> HitBody;

	FString ModelName;
};
