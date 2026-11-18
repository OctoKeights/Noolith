#include "NoolithPhysics.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithServerEntities.h"
#include "NoolithSkeletal.h"

#include "Components/PointLightComponent.h"
#include "Components/SkeletalMeshComponent.h"
#include "Components/SpotLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Dom/JsonObject.h"
#include "Engine/CollisionProfile.h"
#include "Engine/GameInstance.h"
#include "Engine/SkeletalMesh.h"
#include "Engine/StaticMesh.h"
#include "Engine/World.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Misc/ScopeLock.h"
#include "PhysicsEngine/BodySetup.h"
#include "PhysicsEngine/ConstraintInstance.h"
#include "PhysicsEngine/PhysicsAsset.h"
#include "PhysicsEngine/PhysicsConstraintTemplate.h"
#include "PhysicsEngine/SkeletalBodySetup.h"
#include "ReferenceSkeleton.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

static TAutoConsoleVariable<int32> CVarNoolithPhysics(
	TEXT("noolith.Physics"),
	1,
	TEXT("The level's loose objects move with physics as in the game: boxes, barrels, doors on their hinges, ")
	TEXT("lamps on their chains (0 = they stay where they are). Applies to levels loaded afterwards."));

bool NoolithPhysicsEnabled()
{
	return CVarNoolithPhysics.GetValueOnGameThread() != 0;
}

namespace NoolithPhysicsDetail
{
	FCriticalSection CacheLock;
	struct FCached
	{
		FDateTime Stamp;
		TSharedPtr<const FNoolithPhysicsLibrary> Library;
	};
	TMap<FString, FCached> Libraries;

	FVector JsonVector(const TSharedPtr<FJsonObject>& Object, const TCHAR* Field)
	{
		const TArray<TSharedPtr<FJsonValue>>* Values = nullptr;
		if (Object.IsValid() && Object->TryGetArrayField(Field, Values) && Values->Num() >= 3)
		{
			return FVector((*Values)[0]->AsNumber(), (*Values)[1]->AsNumber(), (*Values)[2]->AsNumber());
		}
		return FVector::ZeroVector;
	}

	float JsonNumber(const TSharedPtr<FJsonObject>& Object, const TCHAR* Field, float Default = 0.0f)
	{
		double Value = Default;
		return Object.IsValid() && Object->TryGetNumberField(Field, Value) ? static_cast<float>(Value) : Default;
	}

	/** "meshes\\dynamics\\box.ogf", "dynamics/box" -> "meshes/dynamics/box" (physics.json's keys). */
	FString ModelKey(const FString& Model)
	{
		FString Key = Model.ToLower().Replace(TEXT("\\"), TEXT("/")).TrimStartAndEnd();
		for (const TCHAR* Extension : {TEXT(".ogf"), TEXT(".nmesh")})
		{
			if (Key.EndsWith(Extension))
			{
				Key.LeftChopInline(FCString::Strlen(Extension));
			}
		}
		if (!Key.StartsWith(TEXT("meshes/")) && !Key.StartsWith(TEXT("levels/")))
		{
			Key = TEXT("meshes/") + Key;
		}
		return Key;
	}

	/** An X-Ray bone axis (0 X, 1 Y, 2 Z) in Unreal's bone frame: (x, y, z) -> (z, x, y). */
	FVector XrayAxisToUnreal(int32 XrayAxis)
	{
		switch (XrayAxis)
		{
		case 0: return FVector(0, 1, 0);
		case 1: return FVector(0, 0, 1);
		default: return FVector(1, 0, 0);
		}
	}

	/** A joint axis' limits, child relative to parent (the editor's values; X-Ray's engine negates them for ODE). */
	struct FAxisLimit
	{
		float Lo = 0.0f, Hi = 0.0f;
		bool IsLocked() const { return FMath::IsNearlyEqual(Lo, Hi, 1e-4f); } // X-Ray: fsimilar
		bool IsFree() const { return Hi - Lo >= 2.0f * PI; }                 // X-Ray: IsFreeRLimit
		float Mid() const { return 0.5f * (Lo + Hi); }
		float HalfDegrees() const { return FMath::Clamp(FMath::RadiansToDegrees(0.5f * (Hi - Lo)), 0.5f, 179.0f); }
	};

	FAxisLimit Limit(const FNoolithBonePhysics& Bone, int32 XrayAxis)
	{
		return FAxisLimit{Bone.Limits[XrayAxis][0], Bone.Limits[XrayAxis][1]};
	}

	void SetAngular(FConstraintInstance& CI, int32 UnrealAxis /*0 twist (X), 1 swing2 (Y), 2 swing1 (Z)*/, const FAxisLimit* L)
	{
		const EAngularConstraintMotion Motion = !L ? ACM_Locked : L->IsFree() ? ACM_Free : L->IsLocked() ? ACM_Locked : ACM_Limited;
		const float Degrees = L && Motion == ACM_Limited ? L->HalfDegrees() : 0.0f;
		switch (UnrealAxis)
		{
		case 0: CI.SetAngularTwistLimit(Motion, Degrees); break;
		case 1: CI.SetAngularSwing2Limit(Motion, Degrees); break;
		default: CI.SetAngularSwing1Limit(Motion, Degrees); break;
		}
	}

	/** Adds a bone's shape (in the bone's frame) to a body, BoneToBody placing the bone in the body's frame. */
	void AddShape(UBodySetup& Body, const FNoolithBonePhysics& Bone, const FTransform& BoneToBody)
	{
		switch (Bone.Shape)
		{
		case FNoolithBonePhysics::ShapeBox:
		{
			const FTransform Box = FTransform(Bone.BoxRotation, Bone.BoxCenter) * BoneToBody;
			const FVector Size = 2.0f * Bone.BoxHalf.ComponentMax(FVector(0.25f));
			FKBoxElem Elem(static_cast<float>(Size.X), static_cast<float>(Size.Y), static_cast<float>(Size.Z));
			Elem.Center = Box.GetLocation();
			Elem.Rotation = Box.Rotator();
			Body.AggGeom.BoxElems.Add(Elem);
			break;
		}
		case FNoolithBonePhysics::ShapeSphere:
		{
			FKSphereElem Elem(FMath::Max(0.25f, Bone.SphereRadius));
			Elem.Center = BoneToBody.TransformPosition(Bone.SphereCenter);
			Body.AggGeom.SphereElems.Add(Elem);
			break;
		}
		case FNoolithBonePhysics::ShapeCylinder:
		{
			// A true cylinder (X-Ray's dCylinder), as a convex hull of 2 x 16 points.
			const FVector Dir = Bone.CylinderDirection.GetSafeNormal(UE_SMALL_NUMBER, FVector::UpVector);
			FVector U, V;
			Dir.FindBestAxisVectors(U, V);
			const float Radius = FMath::Max(0.25f, Bone.CylinderRadius);
			const FVector HalfLength = Dir * FMath::Max(0.25f, 0.5f * Bone.CylinderHeight);
			FKConvexElem Elem;
			constexpr int32 Sides = 16;
			for (int32 i = 0; i < Sides; ++i)
			{
				const float A = 2.0f * PI * i / Sides;
				const FVector Rim = Bone.CylinderCenter + Radius * (FMath::Cos(A) * U + FMath::Sin(A) * V);
				Elem.VertexData.Add(BoneToBody.TransformPosition(Rim + HalfLength));
				Elem.VertexData.Add(BoneToBody.TransformPosition(Rim - HalfLength));
			}
			Elem.UpdateElemBox();
			Body.AggGeom.ConvexElems.Add(Elem);
			break;
		}
		default:
			break;
		}
	}
}

FString FNoolithShellSettings::Key() const
{
	FString Fixed;
	for (const FName& Bone : FixedBones)
	{
		Fixed += Bone.ToString() + TEXT(",");
	}
	return FString::Printf(TEXT("%u|%.3f|%s"), Type, Mass, *Fixed);
}

TSharedPtr<const FNoolithPhysicsLibrary> FNoolithPhysicsLibrary::Get(const FString& DataDir)
{
	using namespace NoolithPhysicsDetail;
	const FString File = FPaths::Combine(DataDir, TEXT("physics.json"));
	const FDateTime Stamp = IFileManager::Get().GetTimeStamp(*File);
	FScopeLock Lock(&CacheLock);
	if (const FCached* Found = Libraries.Find(DataDir))
	{
		if (Found->Stamp == Stamp)
		{
			return Found->Library;
		}
	}
	FCached& Entry = Libraries.FindOrAdd(DataDir);
	Entry.Stamp = Stamp;
	Entry.Library.Reset();

	FString Text;
	TSharedPtr<FJsonObject> Json;
	if (Stamp == FDateTime::MinValue() || !FFileHelper::LoadFileToString(Text, *File) ||
		!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Text), Json) || !Json.IsValid())
	{
		return nullptr;
	}
	TSharedPtr<FNoolithPhysicsLibrary> Library = MakeShared<FNoolithPhysicsLibrary>();
	Library->Version = static_cast<int32>(JsonNumber(Json, TEXT("version")));
	const TSharedPtr<FJsonObject>* ModelsJson = nullptr;
	if (Json->TryGetObjectField(TEXT("models"), ModelsJson))
	{
		for (const auto& Pair : (*ModelsJson)->Values)
		{
			TArray<FNoolithBonePhysics>& Bones = Library->Models.Add(Pair.Key.ToLower());
			for (const TSharedPtr<FJsonValue>& Value : Pair.Value->AsArray())
			{
				const TSharedPtr<FJsonObject> O = Value->AsObject();
				if (!O.IsValid())
				{
					continue;
				}
				FNoolithBonePhysics& B = Bones.AddDefaulted_GetRef();
				B.Bone = FName(*O->GetStringField(TEXT("name")));
				B.Parent = FName(*O->GetStringField(TEXT("parent")));
				B.Material = O->GetStringField(TEXT("material"));
				B.Shape = static_cast<uint16>(JsonNumber(O, TEXT("shape")));
				B.ShapeFlags = static_cast<uint16>(JsonNumber(O, TEXT("shapeFlags")));
				const TSharedPtr<FJsonObject>* Shape = nullptr;
				if (O->TryGetObjectField(TEXT("box"), Shape))
				{
					const TArray<TSharedPtr<FJsonValue>>* Q = nullptr;
					if ((*Shape)->TryGetArrayField(TEXT("rotation"), Q) && Q->Num() == 4)
					{
						B.BoxRotation = FQuat((*Q)[0]->AsNumber(), (*Q)[1]->AsNumber(), (*Q)[2]->AsNumber(), (*Q)[3]->AsNumber()).GetNormalized();
					}
					B.BoxCenter = JsonVector(*Shape, TEXT("center"));
					B.BoxHalf = JsonVector(*Shape, TEXT("half")).GetAbs();
				}
				if (O->TryGetObjectField(TEXT("sphere"), Shape))
				{
					B.SphereCenter = JsonVector(*Shape, TEXT("center"));
					B.SphereRadius = JsonNumber(*Shape, TEXT("radius"));
				}
				if (O->TryGetObjectField(TEXT("cylinder"), Shape))
				{
					B.CylinderCenter = JsonVector(*Shape, TEXT("center"));
					B.CylinderDirection = JsonVector(*Shape, TEXT("direction"));
					B.CylinderHeight = JsonNumber(*Shape, TEXT("height"));
					B.CylinderRadius = JsonNumber(*Shape, TEXT("radius"));
				}
				B.Joint = static_cast<uint32>(JsonNumber(O, TEXT("joint")));
				const TArray<TSharedPtr<FJsonValue>>* Limits = nullptr;
				if (O->TryGetArrayField(TEXT("limits"), Limits))
				{
					for (int32 Axis = 0; Axis < 3 && Axis < Limits->Num(); ++Axis)
					{
						const TArray<TSharedPtr<FJsonValue>>& L = (*Limits)[Axis]->AsArray();
						for (int32 k = 0; k < 4 && k < L.Num(); ++k)
						{
							B.Limits[Axis][k] = static_cast<float>(L[k]->AsNumber());
						}
					}
				}
				B.IkFlags = static_cast<uint32>(JsonNumber(O, TEXT("ikFlags")));
				B.BreakForce = JsonNumber(O, TEXT("breakForce"));
				B.BreakTorque = JsonNumber(O, TEXT("breakTorque"));
				B.Friction = JsonNumber(O, TEXT("friction"));
				B.Mass = JsonNumber(O, TEXT("mass"));
				B.CenterOfMass = JsonVector(O, TEXT("centerOfMass"));
			}
		}
	}
	Entry.Library = Library;
	return Library;
}

const TArray<FNoolithBonePhysics>* FNoolithPhysicsLibrary::Find(const FString& Model) const
{
	return Models.Find(NoolithPhysicsDetail::ModelKey(Model));
}

UPhysicsAsset* NoolithBuildPhysicsAsset(USkeletalMesh* Mesh, const TArray<FNoolithBonePhysics>& Bones,
	const FNoolithShellSettings& Settings, UObject* Outer)
{
	using namespace NoolithPhysicsDetail;
	if (!Mesh)
	{
		return nullptr;
	}
	const FReferenceSkeleton& Ref = Mesh->GetRefSkeleton();
	const int32 Count = Ref.GetNum();
	if (Count == 0)
	{
		return nullptr;
	}

	// Bind pose in component space (the reference skeleton lists parents before children).
	TArray<FTransform> Component;
	Component.SetNum(Count);
	for (int32 i = 0; i < Count; ++i)
	{
		const int32 Parent = Ref.GetParentIndex(i);
		Component[i] = Parent == INDEX_NONE ? Ref.GetRefBonePose()[i] : Ref.GetRefBonePose()[i] * Component[Parent];
	}
	TMap<FName, const FNoolithBonePhysics*> ByName;
	for (const FNoolithBonePhysics& B : Bones)
	{
		ByName.Add(B.Bone, &B);
	}

	UPhysicsAsset* Asset = NewObject<UPhysicsAsset>(Outer ? Outer : GetTransientPackage());
	struct FElement
	{
		int32 Bone = INDEX_NONE;
		USkeletalBodySetup* Body = nullptr;
		float Mass = 0.0f;
		int32 Parent = INDEX_NONE; // element it hangs from, INDEX_NONE for a root or a free one
		const FNoolithBonePhysics* Joint = nullptr;
		bool bFixed = false;
	};
	TArray<FElement> Elements;
	TArray<int32> ElementOf;
	ElementOf.Init(INDEX_NONE, Count);

	auto NewElement = [&](int32 Bone, int32 Parent, const FNoolithBonePhysics* Joint) -> int32
	{
		FElement& E = Elements.AddDefaulted_GetRef();
		E.Bone = Bone;
		E.Parent = Parent;
		E.Joint = Joint;
		E.Body = NewObject<USkeletalBodySetup>(Asset);
		E.Body->BoneName = Ref.GetBoneName(Bone);
		E.Body->CollisionTraceFlag = CTF_UseSimpleAsComplex;
		return Elements.Num() - 1;
	};

	if (Settings.Type == 0)
	{
		// X-Ray's box shell (P_build_SimpleShell): one box around the model, on the root bone.
		const int32 E = NewElement(0, INDEX_NONE, nullptr);
		const FBox Box = Mesh->GetBounds().GetBox();
		const FVector Size = Box.GetSize();
		FKBoxElem Elem(static_cast<float>(Size.X), static_cast<float>(Size.Y), static_cast<float>(Size.Z));
		const FTransform InRoot = FTransform(Box.GetCenter()).GetRelativeTransform(Component[0]);
		Elem.Center = InRoot.GetLocation();
		Elem.Rotation = InRoot.Rotator();
		Elements[E].Body->AggGeom.BoxElems.Add(Elem);
		Elements[E].Mass = Settings.Mass > 0.0f ? Settings.Mass : 10.0f;
		ElementOf.Init(E, Count);
	}
	else
	{
		// CPHShell::AddElementRecursive, bone by bone from the root.
		for (int32 i = 0; i < Count; ++i)
		{
			const FNoolithBonePhysics* B = ByName.FindRef(Ref.GetBoneName(i));
			const int32 ParentBone = Ref.GetParentIndex(i);
			const int32 ParentElement = ParentBone == INDEX_NONE ? INDEX_NONE : ElementOf[ParentBone];
			const bool bShape = B && B->HasPhysicsShape();
			if (ParentElement == INDEX_NONE)
			{
				ElementOf[i] = NewElement(i, INDEX_NONE, nullptr);
			}
			else if (bShape && B->Joint != FNoolithBonePhysics::JointRigid)
			{
				// A new body; joined to the parent's unless the joint is "none" (a free part).
				ElementOf[i] = NewElement(i, B->Joint == FNoolithBonePhysics::JointNone ? INDEX_NONE : ParentElement, B);
			}
			else
			{
				ElementOf[i] = ParentElement; // rigid with the parent (with its shape), or no shape
			}
			if (bShape)
			{
				FElement& E = Elements[ElementOf[i]];
				AddShape(*E.Body, *B, Component[i].GetRelativeTransform(Component[E.Bone]));
				E.Mass += FMath::Max(0.0f, B->Mass);
			}
		}
		// A chain's mass is the spawn's (CPhysicsShell::setMass1), shared as the bones have it.
		if ((Settings.Type == 1 || Settings.Type == 2) && Settings.Mass > 0.0f)
		{
			float Total = 0.0f;
			for (const FElement& E : Elements)
			{
				Total += E.Mass;
			}
			for (FElement& E : Elements)
			{
				E.Mass = Total > 0.0f ? E.Mass * Settings.Mass / Total : Settings.Mass / Elements.Num();
			}
		}
	}

	// Fixed bones hold their body still (a fixed chain: its root).
	for (const FName& Fixed : Settings.FixedBones)
	{
		const int32 Bone = Ref.FindBoneIndex(Fixed);
		if (Bone != INDEX_NONE && ElementOf[Bone] != INDEX_NONE)
		{
			Elements[ElementOf[Bone]].bFixed = true;
		}
	}
	if (Settings.Type == 1 && Elements.Num() > 0)
	{
		Elements[0].bFixed = true;
	}

	// Bodies; elements without a shape (a root bone with none) get no body and pass their joints on.
	// A fixed one still holds what hangs from it: X-Ray makes the element anyway (AddElementRecursive
	// always creates the root's) and fixes it to the world, so here it gets a tiny kinematic body
	// for the joints to hold on to.
	bool bAnyShape = false;
	for (const FElement& E : Elements)
	{
		bAnyShape |= E.Body->AggGeom.GetElementCount() > 0;
	}
	TArray<bool> HasBody;
	HasBody.Init(false, Elements.Num());
	for (int32 e = 0; e < Elements.Num(); ++e)
	{
		FElement& E = Elements[e];
		if (E.Body->AggGeom.GetElementCount() == 0)
		{
			if (!E.bFixed || !bAnyShape)
			{
				continue;
			}
			E.Body->AggGeom.SphereElems.Add(FKSphereElem(0.5f)); // 1 cm across, at the bone
		}
		HasBody[e] = true;
		E.Body->PhysicsType = E.bFixed ? PhysType_Kinematic : PhysType_Default;
		E.Body->DefaultInstance.SetMassOverride(FMath::Max(0.1f, E.Mass), true);
		E.Body->CreatePhysicsMeshes();
		Asset->SkeletalBodySetups.Add(E.Body);
	}
	if (Asset->SkeletalBodySetups.Num() == 0)
	{
		return nullptr;
	}

	// Joints (PHShellBuildJoint.h's BuildJoint), between bodies.
	for (int32 e = 0; e < Elements.Num(); ++e)
	{
		const FElement& E = Elements[e];
		int32 P = E.Parent;
		while (P != INDEX_NONE && !HasBody[P])
		{
			P = Elements[P].Parent;
		}
		if (!HasBody[e] || P == INDEX_NONE || !E.Joint)
		{
			continue;
		}
		const FNoolithBonePhysics& J = *E.Joint;
		const int32 ParentBone = Elements[P].Bone;

		// Constraint frames: the child's at its bone's origin with X along the twist axis, the
		// parent's the same in the bind pose, turned to the middle of each limited range (Unreal's
		// limits are symmetric).
		FVector Twist, Swing2;
		FAxisLimit Limits[3]; // twist, swing2, swing1 (Unreal axes X, Y, Z of the frame)
		int32 XrayAxes[3] = {0, 1, 2};
		bool bAngular[3] = {false, false, false};
		bool bLinearX = false;
		FAxisLimit Linear;
		switch (J.Joint)
		{
		case FNoolithBonePhysics::JointCloth:
			// ball: every axis free
			Limits[0] = Limits[1] = Limits[2] = FAxisLimit{-PI, PI};
			bAngular[0] = bAngular[1] = bAngular[2] = true;
			break;
		case FNoolithBonePhysics::JointGeneric:
		{
			const bool bEqX = Limit(J, 0).IsLocked(), bEqY = Limit(J, 1).IsLocked(), bEqZ = Limit(J, 2).IsLocked();
			int32 HingeAxis = INDEX_NONE;
			if (bEqX && bEqY) HingeAxis = 2;
			else if (bEqX && bEqZ) HingeAxis = 1;
			else if (bEqY && bEqZ) HingeAxis = 0;
			if (HingeAxis != INDEX_NONE)
			{
				XrayAxes[0] = HingeAxis;
				XrayAxes[1] = (HingeAxis + 1) % 3;
				XrayAxes[2] = (HingeAxis + 2) % 3;
				Limits[0] = Limit(J, HingeAxis);
				bAngular[0] = true; // the other two stay locked
			}
			else
			{
				// X-Ray's full control joint: each axis limited by its own range.
				for (int32 k = 0; k < 3; ++k)
				{
					Limits[k] = Limit(J, XrayAxes[k]);
					bAngular[k] = true;
				}
			}
			break;
		}
		case FNoolithBonePhysics::JointWheel:
			// hinge2: turns freely about the bone's Z, steers about X within its first limit
			XrayAxes[0] = 2;
			XrayAxes[1] = 0;
			XrayAxes[2] = 1;
			Limits[0] = FAxisLimit{-PI, PI};
			Limits[1] = Limit(J, 0);
			bAngular[0] = bAngular[1] = true;
			break;
		case FNoolithBonePhysics::JointSlider:
			// slides along the bone's X within the first limit (metres), turns about it within the second
			XrayAxes[0] = 0;
			XrayAxes[1] = 1;
			XrayAxes[2] = 2;
			bLinearX = true;
			Linear = FAxisLimit{-J.Limits[0][1] * 100.0f, -J.Limits[0][0] * 100.0f};
			Limits[0] = Limit(J, 1);
			bAngular[0] = true;
			break;
		default:
			break;
		}
		Twist = XrayAxisToUnreal(XrayAxes[0]);
		Swing2 = XrayAxisToUnreal(XrayAxes[1]);
		const FQuat FrameRotation = FRotationMatrix::MakeFromXY(Twist, Swing2).ToQuat();
		FQuat Mid = FQuat::Identity;
		for (int32 k = 0; k < 3; ++k)
		{
			if (bAngular[k] && !Limits[k].IsFree() && !Limits[k].IsLocked())
			{
				Mid = Mid * FQuat(XrayAxisToUnreal(XrayAxes[k]), Limits[k].Mid());
			}
		}
		const FTransform ChildInParent = Component[E.Bone].GetRelativeTransform(Component[ParentBone]);
		FVector Slide = FVector::ZeroVector;
		if (bLinearX)
		{
			Slide = Twist * Linear.Mid();
		}

		UPhysicsConstraintTemplate* Template = NewObject<UPhysicsConstraintTemplate>(Asset);
		FConstraintInstance& CI = Template->DefaultInstance;
		CI.ConstraintBone1 = Ref.GetBoneName(E.Bone);
		CI.ConstraintBone2 = Ref.GetBoneName(ParentBone);
		CI.JointName = CI.ConstraintBone1;
		CI.SetRefFrame(EConstraintFrame::Frame1, FTransform(FrameRotation));
		CI.SetRefFrame(EConstraintFrame::Frame2, FTransform(Mid * FrameRotation, Slide) * ChildInParent);
		CI.SetDisableCollision(true);
		CI.SetLinearXLimit(bLinearX ? (Linear.IsLocked() ? LCM_Locked : LCM_Limited) : LCM_Locked, bLinearX ? FMath::Max(0.1f, 0.5f * (Linear.Hi - Linear.Lo)) : 0.0f);
		CI.SetLinearYLimit(LCM_Locked, 0.0f);
		CI.SetLinearZLimit(LCM_Locked, 0.0f);
		for (int32 k = 0; k < 3; ++k)
		{
			SetAngular(CI, k, bAngular[k] ? &Limits[k] : nullptr);
		}
		if (J.IkFlags & 1)
		{
			// Breakable joint: force N -> kg cm/s^2, torque N m -> kg cm^2/s^2.
			CI.SetLinearBreakable(J.BreakForce > 0.0f, J.BreakForce * 100.0f);
			CI.SetAngularBreakable(J.BreakTorque > 0.0f, J.BreakTorque * 10000.0f);
		}
		if (J.Friction > 0.0f)
		{
			// X-Ray: the joint's motor holds zero speed with at most "friction" N m (SetForceAndVelocity).
			CI.SetAngularDriveMode(EAngularDriveMode::SLERP);
			CI.SetAngularVelocityDriveSLERP(true);
			CI.SetAngularVelocityTarget(FVector::ZeroVector);
			CI.SetAngularDriveParams(0.0f, J.Friction * 1.0e5f, J.Friction * 1.0e4f);
		}

		Asset->ConstraintSetup.Add(Template);
	}

	Asset->UpdateBodySetupIndexMap();
	Asset->UpdateBoundsBodiesArray();
	return Asset;
}

UNoolithPhysicsSubsystem* UNoolithPhysicsSubsystem::Get(const UObject* WorldContext)
{
	const UWorld* World = WorldContext ? WorldContext->GetWorld() : nullptr;
	const UGameInstance* GameInstance = World ? World->GetGameInstance() : nullptr;
	return GameInstance ? GameInstance->GetSubsystem<UNoolithPhysicsSubsystem>() : nullptr;
}

UPhysicsAsset* UNoolithPhysicsSubsystem::GetPhysicsAsset(const FString& Model, USkeletalMesh* Mesh, const FNoolithShellSettings& Settings)
{
	const FString Key = NoolithPhysicsDetail::ModelKey(Model) + TEXT("|") + Settings.Key();
	if (TObjectPtr<UPhysicsAsset>* Found = Cache.Find(Key))
	{
		return *Found;
	}
	UPhysicsAsset* Asset = nullptr;
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	const TSharedPtr<const FNoolithPhysicsLibrary> Library = Assets ? FNoolithPhysicsLibrary::Get(Assets->GetGameDataDir()) : nullptr;
	const TArray<FNoolithBonePhysics>* Bones = Library ? Library->Find(Model) : nullptr;
	if (Bones || Settings.Type == 0)
	{
		static const TArray<FNoolithBonePhysics> NoBones;
		Asset = NoolithBuildPhysicsAsset(Mesh, Bones ? *Bones : NoBones, Settings, this);
		if (!Asset && Settings.Type != 0)
		{
			// No bone has a shape: the box around the model, as X-Ray's box type.
			FNoolithShellSettings Box = Settings;
			Box.Type = 0;
			Asset = NoolithBuildPhysicsAsset(Mesh, NoBones, Box, this);
		}
	}
	Cache.Add(Key, Asset);
	return Asset;
}

ANoolithPhysicObject::ANoolithPhysicObject()
{
	PrimaryActorTick.bCanEverTick = false;
	Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	Root->SetMobility(EComponentMobility::Movable);
	SetRootComponent(Root);
}

bool ANoolithPhysicObject::Setup(const FString& Model, const FNoolithShellSettings& Settings, bool bAwake, bool bSimulate)
{
	UNoolithSkeletalSubsystem* Skeletal = UNoolithSkeletalSubsystem::Get(this);
	UNoolithPhysicsSubsystem* Physics = UNoolithPhysicsSubsystem::Get(this);
	FString Error;
	USkeletalMesh* Mesh = Skeletal ? Skeletal->LoadSkeletalMesh(Model, Error) : nullptr;
	UPhysicsAsset* Asset = Mesh && Physics ? Physics->GetPhysicsAsset(Model, Mesh, Settings) : nullptr;
	if (!Mesh || !Asset)
	{
		return SetupStatic(Model, Settings, bAwake, bSimulate);
	}

	SkeletalMesh = NewObject<USkeletalMeshComponent>(this, TEXT("Mesh"));
	SkeletalMesh->SetupAttachment(Root);
	SkeletalMesh->SetMobility(EComponentMobility::Movable);
	SkeletalMesh->SetSkeletalMeshAsset(Mesh);
	SkeletalMesh->SetPhysicsAsset(Asset, true);
	SkeletalMesh->SetCollisionProfileName(UCollisionProfile::PhysicsActor_ProfileName);
	SkeletalMesh->bBlendPhysics = true;
	SkeletalMesh->RegisterComponent();
	if (bSimulate)
	{
		SkeletalMesh->SetSimulatePhysics(true);
		// Fixed bones stay with the model (X-Ray fixes their elements to the world).
		for (const USkeletalBodySetup* Body : Asset->SkeletalBodySetups)
		{
			if (Body && Body->PhysicsType == PhysType_Kinematic)
			{
				if (FBodyInstance* Instance = SkeletalMesh->GetBodyInstance(Body->BoneName))
				{
					Instance->SetInstanceSimulatePhysics(false);
				}
			}
		}
		if (!bAwake)
		{
			SkeletalMesh->PutAllRigidBodiesToSleep();
		}
	}
	return true;
}

bool ANoolithPhysicObject::SetupStatic(const FString& Model, const FNoolithShellSettings& Settings, bool bAwake, bool bSimulate)
{
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	FString Error;
	UStaticMesh* Mesh = Assets ? Assets->LoadMesh(NoolithPhysicsDetail::ModelKey(Model), Error) : nullptr;
	if (!Mesh)
	{
		return false;
	}
	// X-Ray's box shell: the model's bounding box (the runtime meshes have no collision of their own).
	Mesh->CreateBodySetup();
	UBodySetup* Body = Mesh->GetBodySetup();
	if (Body && Body->AggGeom.GetElementCount() == 0)
	{
		const FBox Box = Mesh->GetBoundingBox();
		const FVector Size = Box.GetSize().ComponentMax(FVector(1.0));
		FKBoxElem Elem(static_cast<float>(Size.X), static_cast<float>(Size.Y), static_cast<float>(Size.Z));
		Elem.Center = Box.GetCenter();
		Body->AggGeom.BoxElems.Add(Elem);
		Body->CollisionTraceFlag = CTF_UseSimpleAsComplex;
		Body->CreatePhysicsMeshes();
	}

	StaticMesh = NewObject<UStaticMeshComponent>(this, TEXT("Mesh"));
	StaticMesh->SetupAttachment(Root);
	StaticMesh->SetMobility(EComponentMobility::Movable);
	StaticMesh->SetStaticMesh(Mesh);
	StaticMesh->SetCollisionProfileName(UCollisionProfile::PhysicsActor_ProfileName);
	StaticMesh->RegisterComponent();
	if (bSimulate)
	{
		StaticMesh->SetMassOverrideInKg(NAME_None, Settings.Mass > 0.0f ? Settings.Mass : 10.0f, true);
		StaticMesh->SetSimulatePhysics(true);
		if (!bAwake)
		{
			StaticMesh->PutRigidBodyToSleep();
		}
	}
	return true;
}

void ANoolithPhysicObject::AddLamp(const FNoolithHangingLampState& Lamp)
{
	USceneComponent* Parent = SkeletalMesh ? static_cast<USceneComponent*>(SkeletalMesh) : static_cast<USceneComponent*>(StaticMesh);
	if (!Parent || Lamp.Health <= 0.0f)
	{
		return;
	}
	static const IConsoleVariable* Intensity = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.LampIntensity"));
	static const IConsoleVariable* Shadows = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.LampShadows"));
	const float IntensityScale = Intensity ? Intensity->GetFloat() : 5.0f;
	const bool bShadows = !Shadows || Shadows->GetInt() != 0;

	auto AddLight = [&](bool bSpot, const FString& BoneName, const FLinearColor& Color, float RangeMetres, bool bCastShadow)
	{
		const float Brightness = FMath::Max3(Color.R, Color.G, Color.B);
		if (Brightness <= KINDA_SMALL_NUMBER || RangeMetres <= 0.0f)
		{
			return;
		}
		UPointLightComponent* Light = bSpot ? NewObject<USpotLightComponent>(this) : NewObject<UPointLightComponent>(this);
		const FName Bone(*BoneName);
		const bool bOnBone = SkeletalMesh && !BoneName.IsEmpty() && SkeletalMesh->DoesSocketExist(Bone);
		Light->SetupAttachment(Parent, bOnBone ? Bone : NAME_None);
		Light->SetMobility(EComponentMobility::Movable);
		Light->bUseInverseSquaredFalloff = false; // X-Ray: saturate(1 - d^2 / range^2), as ANoolithLamp
		Light->LightFalloffExponent = 1.0f;
		Light->SpecularScale = 0.2f;
		Light->SetLightColor(Color / Brightness);
		Light->SetIntensity(Brightness * IntensityScale);
		Light->SetAttenuationRadius(RangeMetres * 100.0f);
		Light->SetCastShadows(bCastShadow && bShadows);
		if (USpotLightComponent* Spot = Cast<USpotLightComponent>(Light))
		{
			// X-Ray's cone is the whole angle, clamped to 1..120 degrees; the light shines along the bone's Z (Unreal X).
			const float Cone = FMath::Clamp(FMath::RadiansToDegrees(Lamp.SpotConeAngle), 1.0f, 120.0f);
			Spot->SetOuterConeAngle(0.5f * Cone);
			Spot->SetInnerConeAngle(0.0f);
		}
		Light->RegisterComponent();
		Lights.Add(Light);
	};

	const FLinearColor LampColor = Lamp.LightColor();
	AddLight((Lamp.Flags & FNoolithHangingLampState::TypeSpot) != 0, Lamp.LightMainBone, LampColor, Lamp.Range,
		(Lamp.Flags & FNoolithHangingLampState::CastShadow) != 0);
	if ((Lamp.Flags & FNoolithHangingLampState::PointAmbient) && Lamp.AmbientRadius > 0.0f && Lamp.AmbientPower > 0.0f)
	{
		AddLight(false, Lamp.LightAmbientBone, LampColor * Lamp.AmbientPower, Lamp.AmbientRadius, false);
	}
}
