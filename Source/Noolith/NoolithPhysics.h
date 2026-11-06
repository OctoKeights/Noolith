#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Subsystems/GameInstanceSubsystem.h"

#include "NoolithPhysics.generated.h"

class UPhysicsAsset;
class USkeletalMesh;
class USkeletalMeshComponent;
class UStaticMeshComponent;
class ULocalLightComponent;
struct FNoolithHangingLampState;

/**
 * One bone's physics, as the game's model stores it (OGF_S_IKDATA, converted into physics.json):
 * its collision shape, the joint to its parent and its mass. Unreal space, cm, in the bone's frame.
 */
struct FNoolithBonePhysics
{
	enum EShape : uint16 { ShapeNone = 0, ShapeBox = 1, ShapeSphere = 2, ShapeCylinder = 3 };
	enum EShapeFlags : uint16 { NoPickable = 1 << 0, RemoveAfterBreak = 1 << 1, NoPhysics = 1 << 2 };
	enum EJoint : uint32 { JointRigid = 0, JointCloth = 1, JointGeneric = 2, JointWheel = 3, JointNone = 4, JointSlider = 5 };

	FName Bone, Parent;
	FString Material;
	uint16 Shape = ShapeNone;
	uint16 ShapeFlags = 0;
	FQuat BoxRotation = FQuat::Identity;
	FVector BoxCenter = FVector::ZeroVector, BoxHalf = FVector::ZeroVector;
	FVector SphereCenter = FVector::ZeroVector;
	float SphereRadius = 0.0f;
	FVector CylinderCenter = FVector::ZeroVector, CylinderDirection = FVector::UpVector;
	float CylinderHeight = 0.0f, CylinderRadius = 0.0f;
	uint32 Joint = JointRigid;
	/** Per X-Ray bone axis (X, Y, Z): min, max as the editor stores them (radians), spring, damping. */
	float Limits[3][4] = {};
	uint32 IkFlags = 0;
	float BreakForce = 0.0f, BreakTorque = 0.0f, Friction = 0.0f;
	float Mass = 0.0f;
	FVector CenterOfMass = FVector::ZeroVector;

	/** X-Ray's shape_is_physic: a shape that takes part in the physics. */
	bool HasPhysicsShape() const { return Shape != ShapeNone && (ShapeFlags & NoPhysics) == 0; }
};

/** physics.json of a converted game: every skeleton model's bone physics. Cached per data folder. */
class NOOLITH_API FNoolithPhysicsLibrary
{
public:
	/** nullptr if the game has no physics.json (converted before it existed). */
	static TSharedPtr<const FNoolithPhysicsLibrary> Get(const FString& DataDir);

	/** The physics of a model ("meshes/dynamics/box/box_wood_01"), or nullptr. */
	const TArray<FNoolithBonePhysics>* Find(const FString& Model) const;

	int32 Version = 0;

private:
	TMap<FString, TArray<FNoolithBonePhysics>> Models;
};

/** noolith.Physics: level objects move with physics. */
NOOLITH_API bool NoolithPhysicsEnabled();

/** How a physic object's shell is built (X-Ray's EPOType with the spawn's fixed bones). */
struct FNoolithShellSettings
{
	uint32 Type = 3;           // 0 box, 1 fixed chain, 2 free chain, 3 skeleton
	float Mass = 0.0f;         // kg: the box's mass, or a chain's total mass (0: the bones' own)
	TArray<FName> FixedBones;  // held still: a door's frame, the hook of a hanging lamp

	FString Key() const;
};

/**
 * X-Ray's physics shell for a skeleton (CPHShell::AddElementRecursive, PHShellBuildJoint.h) as an
 * Unreal physics asset: a body for the root and for every bone with a shape and a joint; a bone
 * with a rigid joint adds its shape to its parent's body; hinges, ball joints and three-axis
 * joints with the bone's limits; joint friction; breakable joints; fixed bones kinematic.
 */
NOOLITH_API UPhysicsAsset* NoolithBuildPhysicsAsset(USkeletalMesh* Mesh, const TArray<FNoolithBonePhysics>& Bones,
	const FNoolithShellSettings& Settings, UObject* Outer);

/** Physics assets made so far, per model and shell settings. */
UCLASS()
class NOOLITH_API UNoolithPhysicsSubsystem : public UGameInstanceSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithPhysicsSubsystem* Get(const UObject* WorldContext);

	/** The physics asset for a model's skeletal mesh, built on first use; nullptr without physics data. */
	UPhysicsAsset* GetPhysicsAsset(const FString& Model, USkeletalMesh* Mesh, const FNoolithShellSettings& Settings);

	void ClearCache() { Cache.Reset(); }

private:
	UPROPERTY(Transient)
	TMap<FString, TObjectPtr<UPhysicsAsset>> Cache;
};

/**
 * A loose object of the level that the physics moves: a box, a barrel, a door on its hinges, a
 * lamp swinging on its chain (X-Ray's CPhysicObject and CHangingLamp). Skeleton models get the
 * game's own physics shell; other models (and X-Ray's "box" type) a box around the model.
 * Console: noolith.Physics (0 = level objects stay where they are).
 */
UCLASS()
class NOOLITH_API ANoolithPhysicObject : public AActor
{
	GENERATED_BODY()

public:
	ANoolithPhysicObject();

	/** Builds the model with its physics. bAwake: starts moving at once (else it sleeps until touched). */
	bool Setup(const FString& Model, const FNoolithShellSettings& Settings, bool bAwake, bool bSimulate = true);

	/** Adds the lamp's lights (on its light bones) as a hanging lamp has them. */
	void AddLamp(const FNoolithHangingLampState& Lamp);

	USkeletalMeshComponent* GetSkeletalMesh() const { return SkeletalMesh; }
	UStaticMeshComponent* GetStaticMesh() const { return StaticMesh; }

private:
	bool SetupStatic(const FString& Model, const FNoolithShellSettings& Settings, bool bAwake, bool bSimulate);

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<USceneComponent> Root;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<USkeletalMeshComponent> SkeletalMesh;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<UStaticMeshComponent> StaticMesh;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TArray<TObjectPtr<ULocalLightComponent>> Lights;
};
