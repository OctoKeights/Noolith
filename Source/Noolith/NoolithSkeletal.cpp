#include "NoolithSkeletal.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithMeshLoader.h"

#include "Animation/AnimNodeBase.h"
#include "Animation/Skeleton.h"
#include "Components/CapsuleComponent.h"
#include "Components/SkeletalMeshComponent.h"
#include "Dom/JsonObject.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/SkeletalMesh.h"
#include "Engine/SkinnedAssetCommon.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/Pawn.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "ReferenceSkeleton.h"
#include "Rendering/SkeletalMeshLODRenderData.h"
#include "Rendering/SkeletalMeshRenderData.h"
#include "Rendering/SkinWeightVertexBuffer.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

// ---- Skeletal mesh ------------------------------------------------------------------------------

USkeletalMesh* FNoolithSkeletalMeshBuilder::Build(const FNoolithMeshData& Mesh, const TArray<UMaterialInterface*>& SectionMaterials,
	const FString& DebugName, UObject* Outer, FString& OutError)
{
	const int32 VertexCount = Mesh.Positions.Num();
	if (VertexCount == 0 || Mesh.Indices.Num() < 3 || Mesh.Bones.Num() == 0 || Mesh.Skin.Num() != VertexCount)
	{
		OutError = TEXT("not a skinned mesh");
		return nullptr;
	}
	if (Mesh.Bones.Num() > 65535)
	{
		OutError = TEXT("too many bones");
		return nullptr;
	}

	// Unreal wants every bone after its parent: order them so (parents first, file order otherwise).
	TArray<int32> Order;      // new index -> file bone
	TArray<int32> NewIndex;   // file bone -> new index
	NewIndex.Init(INDEX_NONE, Mesh.Bones.Num());
	for (int32 Pass = 0; Order.Num() < Mesh.Bones.Num() && Pass < Mesh.Bones.Num() + 1; ++Pass)
	{
		for (int32 B = 0; B < Mesh.Bones.Num(); ++B)
		{
			const int32 Parent = Mesh.Bones[B].Parent;
			if (NewIndex[B] == INDEX_NONE && (Parent < 0 || Parent >= Mesh.Bones.Num() || NewIndex[Parent] != INDEX_NONE))
			{
				NewIndex[B] = Order.Num();
				Order.Add(B);
			}
		}
	}
	if (Order.Num() != Mesh.Bones.Num())
	{
		OutError = TEXT("bone hierarchy has a loop");
		return nullptr;
	}

	// Unique names: two models can share a base name (or the same one comes back after the cache was
	// cleared), and NewObject with a taken name would rebuild the old object in place while it's in use.
	USkeletalMesh* Skeletal = NewObject<USkeletalMesh>(Outer,
		MakeUniqueObjectName(Outer, USkeletalMesh::StaticClass(), FName(*(TEXT("SK_") + DebugName))), RF_Transient);
	USkeleton* Skeleton = NewObject<USkeleton>(Outer,
		MakeUniqueObjectName(Outer, USkeleton::StaticClass(), FName(*(TEXT("SKEL_") + DebugName))), RF_Transient);
	{
		FReferenceSkeletonModifier Modifier(Skeletal->GetRefSkeleton(), Skeleton);
		TSet<FName> Used;
		for (const int32 B : Order)
		{
			const FNoolithMeshBone& Bone = Mesh.Bones[B];
			FName Name(*Bone.Name.ToLower());
			if (Name.IsNone() || Used.Contains(Name))
			{
				Name = FName(*FString::Printf(TEXT("bone_%d"), B)); // nameless or repeated
			}
			Used.Add(Name);
			const int32 Parent = Bone.Parent >= 0 && Bone.Parent < Mesh.Bones.Num() ? NewIndex[Bone.Parent] : INDEX_NONE;
			Modifier.Add(FMeshBoneInfo(Name, Name.ToString(), Parent), Bone.BindLocal);
		}
	}

	Skeletal->AllocateResourceForRendering();
	FSkeletalMeshRenderData* RenderData = Skeletal->GetResourceForRendering();
	FSkeletalMeshLODRenderData* LOD = new FSkeletalMeshLODRenderData();
	RenderData->LODRenderData.Add(LOD);

	// Vertices: positions, tangent frames, both UV channels, white colour.
	TArray<FVector3f> Positions(Mesh.Positions);
	LOD->StaticVertexBuffers.PositionVertexBuffer.Init(Positions);
	LOD->StaticVertexBuffers.StaticMeshVertexBuffer.SetUseFullPrecisionUVs(true);
	LOD->StaticVertexBuffers.StaticMeshVertexBuffer.Init(VertexCount, 2);
	for (int32 V = 0; V < VertexCount; ++V)
	{
		const FVector3f Z = Mesh.Normals.IsValidIndex(V) ? Mesh.Normals[V] : FVector3f::UpVector;
		const FVector4f T = Mesh.Tangents.IsValidIndex(V) ? Mesh.Tangents[V] : FVector4f(1, 0, 0, 1);
		const FVector3f X(T.X, T.Y, T.Z);
		const FVector3f Y = FVector3f::CrossProduct(Z, X) * (T.W < 0.0f ? -1.0f : 1.0f);
		LOD->StaticVertexBuffers.StaticMeshVertexBuffer.SetVertexTangents(V, X, Y, Z);
		LOD->StaticVertexBuffers.StaticMeshVertexBuffer.SetVertexUV(V, 0, Mesh.UV0.IsValidIndex(V) ? Mesh.UV0[V] : FVector2f::ZeroVector);
		LOD->StaticVertexBuffers.StaticMeshVertexBuffer.SetVertexUV(V, 1, Mesh.UV1.IsValidIndex(V) ? Mesh.UV1[V] : FVector2f::ZeroVector);
	}
	LOD->StaticVertexBuffers.ColorVertexBuffer.InitFromSingleColor(FColor::White, VertexCount);

	// Weights: X-Ray's 8-bit weights (sum 255) as Unreal's 16-bit ones (sum 65535); bone indices
	// into the section's bone map, which is every bone in the new order.
	TArray<FSkinWeightInfo> Weights;
	Weights.SetNumZeroed(VertexCount);
	for (int32 V = 0; V < VertexCount; ++V)
	{
		const FNoolithSkinWeight& In = Mesh.Skin[V];
		FSkinWeightInfo& Out = Weights[V];
		int32 Sum = 0, Strongest = 0;
		for (int32 I = 0; I < 4; ++I)
		{
			const int32 Bone = In.Bones[I] < Mesh.Bones.Num() ? NewIndex[In.Bones[I]] : 0;
			Out.InfluenceBones[I] = static_cast<FBoneIndexType>(Bone);
			Out.InfluenceWeights[I] = static_cast<uint16>(In.Weights[I] * 65535 / 255);
			Sum += Out.InfluenceWeights[I];
			Strongest = Out.InfluenceWeights[I] > Out.InfluenceWeights[Strongest] ? I : Strongest;
		}
		if (Sum == 0)
		{
			Out.InfluenceWeights[0] = 65535;
		}
		else
		{
			Out.InfluenceWeights[Strongest] = static_cast<uint16>(Out.InfluenceWeights[Strongest] + 65535 - Sum);
		}
	}
	LOD->SkinWeightVertexBuffer.SetMaxBoneInfluences(4);
	LOD->SkinWeightVertexBuffer.SetUse16BitBoneIndex(Mesh.Bones.Num() > 255);
	LOD->SkinWeightVertexBuffer = Weights;

	TArray<FBoneIndexType> AllBones;
	for (int32 B = 0; B < Order.Num(); ++B)
	{
		AllBones.Add(static_cast<FBoneIndexType>(B));
	}
	LOD->ActiveBoneIndices = AllBones;
	LOD->RequiredBones = AllBones;

	// Sections: one per .nmesh section, each its own material slot.
	TArray<uint32> Indices(Mesh.Indices);
	for (int32 S = 0; S < Mesh.Sections.Num(); ++S)
	{
		const FNoolithMeshSection& In = Mesh.Sections[S];
		FSkelMeshRenderSection& Section = LOD->RenderSections.AddDefaulted_GetRef();
		Section.MaterialIndex = static_cast<uint16>(S);
		Section.BaseIndex = In.FirstIndex;
		Section.NumTriangles = In.IndexCount / 3;
		Section.BaseVertexIndex = 0;
		Section.NumVertices = static_cast<uint32>(VertexCount);
		Section.MaxBoneInfluences = 4;
		Section.BoneMap = AllBones;
		Section.bCastShadow = true;
		Section.bVisibleInRayTracing = true;
		Section.DuplicatedVerticesBuffer.Init(1, TMap<int, TArray<int32>>());

		FSkeletalMaterial Material;
		Material.MaterialInterface = SectionMaterials.IsValidIndex(S) ? SectionMaterials[S] : nullptr;
		Material.MaterialSlotName = FName(*FString::Printf(TEXT("Material%d"), S));
		Material.UVChannelData.bInitialized = true;
		Skeletal->GetMaterials().Add(Material);
	}
	LOD->MultiSizeIndexContainer.RebuildIndexBuffer(sizeof(uint32), Indices);

	Skeletal->ResetLODInfo();
	FSkeletalMeshLODInfo& LODInfo = Skeletal->AddLODInfo();
	LODInfo.LODHysteresis = 0.02f;
	// Everything is in memory: nothing to stream in.
	RenderData->NumInlinedLODs = 1;
	RenderData->NumNonOptionalLODs = 1;
	LOD->bStreamedDataInlined = true;
	Skeletal->SetHasVertexColors(false);
	Skeletal->SetImportedBounds(FBoxSphereBounds(FBox(FVector(Mesh.Bounds.Min), FVector(Mesh.Bounds.Max)).ExpandBy(50.0f)));
	Skeletal->CalculateInvRefMatrices();

	Skeleton->MergeAllBonesToBoneTree(Skeletal);
	Skeletal->SetSkeleton(Skeleton);
	Skeletal->InitResources();
	return Skeletal;
}

// ---- Animation sets -----------------------------------------------------------------------------

float FNoolithMotion::Length() const
{
	return static_cast<float>(FMath::Max(Frames, 1)) / 30.0f;
}

bool FNoolithBlend::UpdateTime(float Dt)
{
	// CBlend::update_time: looping motions wrap a frame before their length; the others stop there.
	const float Quant = Dt * Speed;
	Time += Quant;
	constexpr float EndEps = 1.0f / 30.0f + 1e-4f;
	const bool bForward = Quant > 0.0f;
	const bool bEnd = bForward && Time > TimeTotal - EndEps;
	const bool bBegin = !bForward && Time < 0.0f;
	if (!bStopAtEnd)
	{
		if (bBegin)
		{
			Time += TimeTotal;
		}
		if (bEnd)
		{
			Time -= TimeTotal - EndEps;
		}
		Time = FMath::Max(Time, 0.0f);
		return false;
	}
	if (!bEnd && !bBegin)
	{
		return false;
	}
	Time = bEnd ? FMath::Max(TimeTotal - EndEps, 0.0f) : 0.0f;
	bAtEnd = true;
	return true;
}

namespace
{
	struct FNanimReader
	{
		const TArray64<uint8>& Bytes;
		int64 Pos = 0;
		bool bOk = true;

		template <typename T>
		T Get()
		{
			T Value{};
			if (Pos + static_cast<int64>(sizeof(T)) > Bytes.Num())
			{
				bOk = false;
				return Value;
			}
			FMemory::Memcpy(&Value, Bytes.GetData() + Pos, sizeof(T));
			Pos += sizeof(T);
			return Value;
		}

		FString String()
		{
			const uint16 Length = Get<uint16>();
			if (!bOk || Pos + Length > Bytes.Num())
			{
				bOk = false;
				return FString();
			}
			const FUTF8ToTCHAR Converted(reinterpret_cast<const ANSICHAR*>(Bytes.GetData() + Pos), Length);
			Pos += Length;
			return FString(Converted.Length(), Converted.Get());
		}
	};
}

bool FNoolithAnimSet::Load(const FString& File, FString& OutError)
{
	TArray64<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *File))
	{
		OutError = TEXT("cannot read ") + File;
		return false;
	}
	FNanimReader R{Bytes};
	const uint32 Magic = R.Get<uint32>();
	const uint32 Version = R.Get<uint32>();
	if (Magic != 0x4D4E414Eu || Version < 1u || Version > 2u)
	{
		OutError = TEXT("not a .nanim file of this version; convert the game again");
		return false;
	}
	Fps = R.Get<float>();
	const uint32 TrackCount = R.Get<uint32>();
	const uint32 MotionCount = R.Get<uint32>();
	if (TrackCount > 4096 || MotionCount > 100000)
	{
		OutError = TEXT("unreasonable animation set");
		return false;
	}
	for (uint32 T = 0; T < TrackCount; ++T)
	{
		Tracks.Add(R.String().ToLower());
	}
	if (Version >= 2)
	{
		const uint32 PartCount = R.Get<uint32>();
		for (uint32 P = 0; P < PartCount && P < 64 && R.bOk; ++P)
		{
			FNoolithAnimPart& Part = Parts.AddDefaulted_GetRef();
			Part.Name = R.String();
			const uint32 Count = R.Get<uint32>();
			for (uint32 I = 0; I < Count && I < TrackCount && R.bOk; ++I)
			{
				Part.Tracks.Add(static_cast<int32>(R.Get<uint32>()));
			}
		}
	}
	for (uint32 M = 0; M < MotionCount && R.bOk; ++M)
	{
		FNoolithMotion& Motion = Motions.AddDefaulted_GetRef();
		Motion.Name = R.String();
		Motion.Frames = static_cast<int32>(R.Get<uint32>());
		Motion.Flags = R.Get<uint32>();
		Motion.Speed = R.Get<float>();
		Motion.Power = R.Get<float>();
		Motion.Accrue = R.Get<float>();
		Motion.Falloff = R.Get<float>();
		Motion.PartOrBone = R.Get<uint16>();
		R.Get<uint16>();
		Motion.Rotations.SetNum(TrackCount);
		Motion.Translations.SetNum(TrackCount);
		for (uint32 T = 0; T < TrackCount && R.bOk; ++T)
		{
			const uint32 RotationKeys = R.Get<uint32>();
			if (RotationKeys > 1000000u)
			{
				R.bOk = false;
				break;
			}
			TArray<FQuat4f>& Rotations = Motion.Rotations[T];
			Rotations.SetNumUninitialized(RotationKeys);
			for (uint32 K = 0; K < RotationKeys; ++K)
			{
				const float X = R.Get<float>(), Y = R.Get<float>(), Z = R.Get<float>(), W = R.Get<float>();
				Rotations[K] = FQuat4f(X, Y, Z, W).GetNormalized();
			}
			const uint32 TranslationKeys = R.Get<uint32>();
			if (TranslationKeys > 1000000u)
			{
				R.bOk = false;
				break;
			}
			TArray<FVector3f>& Translations = Motion.Translations[T];
			Translations.SetNumUninitialized(TranslationKeys);
			for (uint32 K = 0; K < TranslationKeys; ++K)
			{
				const float X = R.Get<float>(), Y = R.Get<float>(), Z = R.Get<float>();
				Translations[K] = FVector3f(X, Y, Z);
			}
		}
		MotionIndex.Add(Motion.Name.ToLower(), Motions.Num() - 1);
	}
	if (!R.bOk)
	{
		OutError = TEXT("truncated .nanim file");
		return false;
	}
	return true;
}

int32 FNoolithAnimSet::Find(const FString& Name) const
{
	const int32* Found = MotionIndex.Find(Name.ToLower());
	return Found ? *Found : INDEX_NONE;
}

FTransform FNoolithAnimSet::Sample(int32 MotionIndexIn, int32 Track, float Time) const
{
	const FNoolithMotion& Motion = Motions[MotionIndexIn];
	// Dequantize: frame = time x 30, between keys frame and frame + 1 (both modulo the key count;
	// the blend keeps the time inside the motion).
	const float Frame = FMath::Max(Time, 0.0f) * Fps;
	const int32 A = FMath::FloorToInt(Frame);
	const float F = Frame - static_cast<float>(A);
	auto Key = [](int32 Count, int32 Index) { return Index % FMath::Max(Count, 1); };

	FQuat4f Rotation = FQuat4f::Identity;
	if (const TArray<FQuat4f>& R = Motion.Rotations[Track]; R.Num() == 1)
	{
		Rotation = R[0];
	}
	else if (R.Num() > 1)
	{
		Rotation = FQuat4f::Slerp(R[Key(R.Num(), A)], R[Key(R.Num(), A + 1)], F);
	}
	FVector3f Translation = FVector3f::ZeroVector;
	if (const TArray<FVector3f>& T = Motion.Translations[Track]; T.Num() == 1)
	{
		Translation = T[0];
	}
	else if (T.Num() > 1)
	{
		Translation = FMath::Lerp(T[Key(T.Num(), A)], T[Key(T.Num(), A + 1)], F);
	}
	return FTransform(FQuat(Rotation), FVector(Translation));
}

// ---- Anim instance ------------------------------------------------------------------------------

bool FNoolithAnimInstanceProxy::Evaluate(FPoseContext& Output)
{
	Output.ResetToRefPose();
	if (Blends.Num() == 0)
	{
		return true;
	}
	const FBoneContainer& Bones = Output.Pose.GetBoneContainer();
	TArray<const FNoolithBlend*, TInlineAllocator<16>> OnBone;
	for (const FCompactPoseBoneIndex Index : Output.Pose.ForEachBoneIndex())
	{
		const int32 MeshBone = Bones.MakeMeshPoseIndex(Index).GetInt();
		const int32 Part = BoneParts.IsValid() && BoneParts->IsValidIndex(MeshBone) ? (*BoneParts)[MeshBone] : 0;

		// The blends on the bone's partition (oldest first); none: whatever plays elsewhere, so a
		// single motion still moves the whole body.
		OnBone.Reset();
		for (const FNoolithBlend& Blend : Blends)
		{
			if (!Blend.IsFx() && Blend.Part == Part)
			{
				OnBone.Add(&Blend);
			}
		}
		if (OnBone.Num() == 0)
		{
			for (const FNoolithBlend& Blend : Blends)
			{
				if (!Blend.IsFx())
				{
					OnBone.Add(&Blend);
				}
			}
		}
		// FX on this bone or one above it: mixed in with the cycles (Bone_Motion_Start).
		for (const FNoolithBlend& Blend : Blends)
		{
			if (Blend.IsFx() && Blend.FxBones->IsValidIndex(MeshBone) && (*Blend.FxBones)[MeshBone])
			{
				OnBone.Add(&Blend);
			}
		}
		// More than two: strongest first (MixInterlerp sorts them by weight).
		if (OnBone.Num() > 2)
		{
			OnBone.StableSort([](const FNoolithBlend& A, const FNoolithBlend& B) { return A.Amount > B.Amount; });
		}

		// MixInterlerp: each blend in turn, by its share of the weight so far.
		const FTransform Ref = Output.Pose[Index];
		FQuat Rotation = Ref.GetRotation();
		FVector Translation = Ref.GetTranslation();
		float Total = 0.0f;
		for (int32 I = 0; I < OnBone.Num(); ++I)
		{
			const FNoolithBlend& Blend = *OnBone[I];
			const int32 Track = Blend.Tracks.IsValid() && Blend.Tracks->IsValidIndex(MeshBone) ? (*Blend.Tracks)[MeshBone] : INDEX_NONE;
			const FTransform Key = Track != INDEX_NONE ? Blend.Set->Sample(Blend.Motion, Track, Blend.Time) : Ref;
			Total += Blend.Amount;
			const float W = I == 0 ? 1.0f : (Total > KINDA_SMALL_NUMBER ? FMath::Clamp(Blend.Amount / Total, 0.0f, 1.0f) : 0.0f);
			Rotation = FQuat::Slerp(Rotation, Key.GetRotation(), W);
			Translation = FMath::Lerp(Translation, Key.GetTranslation(), W);
		}
		Output.Pose[Index] = FTransform(Rotation.GetNormalized(), Translation);
		if (bRootIdentity && MeshBone == 0)
		{
			Output.Pose[Index] = FTransform::Identity; // the object carries the root's motion
		}
	}
	return true;
}

FAnimInstanceProxy* UNoolithAnimInstance::CreateAnimInstanceProxy()
{
	return new FNoolithAnimInstanceProxy(this);
}

void UNoolithAnimInstance::DestroyAnimInstanceProxy(FAnimInstanceProxy* InProxy)
{
	delete static_cast<FNoolithAnimInstanceProxy*>(InProxy);
}

TSharedPtr<const TArray<int32>> UNoolithAnimInstance::TracksFor(const FNoolithAnimSet& Set)
{
	if (const TSharedPtr<const TArray<int32>>* Found = TrackMaps.Find(&Set))
	{
		return *Found;
	}
	TSharedPtr<TArray<int32>> Tracks = MakeShared<TArray<int32>>();
	const USkeletalMeshComponent* Component = GetSkelMeshComponent();
	const USkeletalMesh* SkeletalMesh = Component ? Component->GetSkeletalMeshAsset() : nullptr;
	if (SkeletalMesh)
	{
		const FReferenceSkeleton& Ref = SkeletalMesh->GetRefSkeleton();
		Tracks->Init(INDEX_NONE, Ref.GetNum());
		for (int32 B = 0; B < Ref.GetNum(); ++B)
		{
			(*Tracks)[B] = Set.Tracks.IndexOfByKey(Ref.GetBoneName(B).ToString().ToLower());
		}
	}
	TrackMaps.Add(&Set, Tracks);
	return Tracks;
}

void UNoolithAnimInstance::SetAnimSets(const TArray<TSharedPtr<const FNoolithAnimSet>>& InSets)
{
	Sets = InSets;
	TrackMaps.Reset();
	Blends.Reset();

	// The skeleton's partitions, from the first set that has them (X-Ray: every set of a
	// skeleton has the same ones).
	PartCount = 1;
	TSharedPtr<TArray<int32>> Parts = MakeShared<TArray<int32>>();
	for (const TSharedPtr<const FNoolithAnimSet>& Set : Sets)
	{
		if (!Set.IsValid() || Set->Parts.Num() == 0)
		{
			continue;
		}
		const TSharedPtr<const TArray<int32>> Tracks = TracksFor(*Set);
		Parts->Init(0, Tracks->Num());
		for (int32 B = 0; B < Tracks->Num(); ++B)
		{
			const int32 Track = (*Tracks)[B];
			for (int32 P = 0; P < Set->Parts.Num() && Track != INDEX_NONE; ++P)
			{
				if (Set->Parts[P].Tracks.Contains(Track))
				{
					(*Parts)[B] = P;
					break;
				}
			}
		}
		PartCount = Set->Parts.Num();
		break;
	}
	BoneParts = Parts;
}

int32 UNoolithAnimInstance::PlayOnPart(const TSharedPtr<const FNoolithAnimSet>& Set, int32 Motion, int32 Part)
{
	const FNoolithMotion& Def = Set->Motions[Motion];
	// Already the newest on this partition and looping: carry on (asked for again, a cycle keeps
	// playing). A stop-at-end motion starts again, as LL_PlayCycle always makes a new blend.
	for (int32 I = Blends.Num() - 1; I >= 0; --I)
	{
		if (!Blends[I].IsFx() && Blends[I].Part == Part)
		{
			const FNoolithBlend& Newest = Blends[I];
			if (Newest.Set == Set && Newest.Motion == Motion && Newest.State != FNoolithBlend::Falloff && !Newest.bStopAtEnd && !Newest.bAtEnd)
			{
				return Newest.Id;
			}
			break;
		}
	}
	// LL_PlayCycle: mixing, what plays on the partition fades out at the new motion's falloff rate
	// (LL_FadeCycle); not mixing, it stops at once (LL_CloseCycle).
	const bool bMix = (Def.Flags & FNoolithMotion::NoMix) == 0;
	for (int32 I = Blends.Num() - 1; I >= 0; --I)
	{
		if (Blends[I].IsFx() || Blends[I].Part != Part)
		{
			continue;
		}
		if (bMix)
		{
			Blends[I].State = FNoolithBlend::Falloff;
			Blends[I].FalloffRate = Def.Falloff;
		}
		else
		{
			Blends.RemoveAt(I);
		}
	}
	// IBlendSetup: weight from (almost) nothing, or full at once; a cycle's power is 1.
	FNoolithBlend& Blend = Blends.AddDefaulted_GetRef();
	Blend.Set = Set;
	Blend.Tracks = TracksFor(*Set);
	Blend.Motion = Motion;
	Blend.Part = Part;
	Blend.Id = NextBlendId++;
	Blend.Power = 1.0f;
	Blend.Speed = Def.Speed;
	Blend.AccrueRate = Def.Accrue;
	Blend.FalloffRate = 0.0f;
	Blend.Amount = bMix ? 1e-4f : 1.0f;
	Blend.State = FNoolithBlend::Accrue;
	Blend.TimeTotal = Def.Length();
	Blend.bStopAtEnd = !Def.Loops();
	const int32 Id = Blend.Id;

	// No more than 16 at a time on a partition (X-Ray's MAX_BLENDED): the oldest go.
	int32 OnPart = 0;
	for (int32 I = Blends.Num() - 1; I >= 0; --I)
	{
		if (!Blends[I].IsFx() && Blends[I].Part == Part && ++OnPart > 16)
		{
			Blends.RemoveAt(I);
		}
	}
	return Id;
}

void UNoolithAnimInstance::PlayFx(const TSharedPtr<const FNoolithAnimSet>& Set, int32 Motion)
{
	// LL_PlayFX: on the motion's bone (the root if none) and everything below it.
	int32 Fx = 0;
	for (const FNoolithBlend& Blend : Blends)
	{
		Fx += Blend.IsFx() ? 1 : 0;
	}
	const USkeletalMeshComponent* Component = GetSkelMeshComponent();
	const USkeletalMesh* SkeletalMesh = Component ? Component->GetSkeletalMeshAsset() : nullptr;
	if (Fx >= 16 || !SkeletalMesh)
	{
		return;
	}
	const FNoolithMotion& Def = Set->Motions[Motion];
	const FReferenceSkeleton& Ref = SkeletalMesh->GetRefSkeleton();
	int32 Bone = 0;
	if (Def.PartOrBone != 0xFFFF && Set->Tracks.IsValidIndex(Def.PartOrBone))
	{
		Bone = FMath::Max(0, Ref.FindBoneIndex(FName(*Set->Tracks[Def.PartOrBone])));
	}
	TSharedPtr<TArray<bool>> Under = MakeShared<TArray<bool>>();
	Under->Init(false, Ref.GetNum());
	for (int32 B = 0; B < Ref.GetNum(); ++B)
	{
		for (int32 P = B; P != INDEX_NONE; P = Ref.GetParentIndex(P))
		{
			if (P == Bone)
			{
				(*Under)[B] = true;
				break;
			}
		}
	}
	FNoolithBlend& Blend = Blends.AddDefaulted_GetRef(); // IFXBlendSetup
	Blend.Set = Set;
	Blend.Tracks = TracksFor(*Set);
	Blend.FxBones = Under;
	Blend.Motion = Motion;
	Blend.Part = INDEX_NONE;
	Blend.Id = NextBlendId++;
	Blend.Power = Def.Power;
	Blend.Speed = Def.Speed;
	Blend.AccrueRate = Def.Accrue;
	Blend.FalloffRate = Def.Falloff;
	Blend.Amount = 1e-4f;
	Blend.State = FNoolithBlend::Accrue;
	Blend.TimeTotal = Def.Length();
	Blend.bStopAtEnd = false;
}

float UNoolithAnimInstance::MotionLength(const FString& MotionName) const
{
	for (int32 S = Sets.Num() - 1; S >= 0; --S)
	{
		const TSharedPtr<const FNoolithAnimSet>& Set = Sets[S];
		const int32 Motion = Set.IsValid() ? Set->Find(MotionName) : INDEX_NONE;
		if (Motion != INDEX_NONE)
		{
			const FNoolithMotion& Def = Set->Motions[Motion];
			return Def.Length() / FMath::Max(Def.Speed, 0.01f);
		}
	}
	return -1.0f;
}

bool UNoolithAnimInstance::Play(const FString& MotionName)
{
	// ID_Cycle_Safe / ID_FX_Safe: the last set that has the name wins (later references override).
	for (int32 S = Sets.Num() - 1; S >= 0; --S)
	{
		const TSharedPtr<const FNoolithAnimSet>& Set = Sets[S];
		const int32 Motion = Set.IsValid() ? Set->Find(MotionName) : INDEX_NONE;
		if (Motion == INDEX_NONE)
		{
			continue;
		}
		const FNoolithMotion& Def = Set->Motions[Motion];
		if (Def.Flags & FNoolithMotion::Fx)
		{
			PlayFx(Set, Motion);
			return true;
		}
		int32 Id = 0;
		if (Def.PartOrBone == 0xFFFF || Def.PartOrBone >= PartCount)
		{
			for (int32 Part = 0; Part < PartCount; ++Part)
			{
				const int32 PartId = PlayOnPart(Set, Motion, Part);
				Id = Id == 0 ? PartId : Id; // (the first partition's blend steers root motion)
			}
		}
		else
		{
			Id = PlayOnPart(Set, Motion, Def.PartOrBone);
		}
		// A root mover carries the object with its root bone, from where it stands now.
		if ((Def.Flags & FNoolithMotion::RootMover) && Id != RootBlendId)
		{
			if (const AActor* Owner = GetOwningActor())
			{
				RootBlendId = Id;
				RootStart = Owner->GetActorTransform();
				// The object keeps moving while nobody looks at it: the pose ticks off screen too.
				if (USkeletalMeshComponent* Component = GetSkelMeshComponent(); Component && !bTickOptionSaved)
				{
					SavedTickOption = static_cast<uint8>(Component->VisibilityBasedAnimTickOption);
					bTickOptionSaved = true;
					Component->VisibilityBasedAnimTickOption = EVisibilityBasedAnimTickOption::AlwaysTickPose;
				}
			}
		}
		return true;
	}
	return false;
}

void UNoolithAnimInstance::EndRootMotion()
{
	RootBlendId = 0;
	if (bTickOptionSaved)
	{
		if (USkeletalMeshComponent* Component = GetSkelMeshComponent())
		{
			Component->VisibilityBasedAnimTickOption = static_cast<EVisibilityBasedAnimTickOption>(SavedTickOption);
		}
		bTickOptionSaved = false;
	}
}

void UNoolithAnimInstance::SyncProxy()
{
	// The pose reads the blends as they are after this frame's update (the proxy's own PreUpdate
	// runs before NativeUpdateAnimation, which would leave it a frame behind). Game thread, outside
	// the worker's evaluation, as UAnimSingleNodeInstance writes its proxy.
	FNoolithAnimInstanceProxy& Proxy = GetProxyOnGameThread<FNoolithAnimInstanceProxy>();
	Proxy.Blends = Blends;
	Proxy.BoneParts = BoneParts;
	Proxy.bRootIdentity = RootBlendId != 0;
}

FString UNoolithAnimInstance::GetMotionName(int32 Part) const
{
	for (int32 I = Blends.Num() - 1; I >= 0; --I)
	{
		if (!Blends[I].IsFx() && Blends[I].Part == Part)
		{
			return Blends[I].Set->Motions[Blends[I].Motion].Name;
		}
	}
	return FString();
}

void UNoolithAnimInstance::NativeUpdateAnimation(float DeltaSeconds)
{
	Super::NativeUpdateAnimation(DeltaSeconds);
	// X-Ray caps a frame's step at 66 ms (CKinematicsAnimated::UpdateTracks).
	const float Dt = FMath::Min(DeltaSeconds, 0.066f);
	for (int32 I = Blends.Num() - 1; I >= 0; --I)
	{
		FNoolithBlend& Blend = Blends[I];
		if (Blend.IsFx())
		{
			// LL_UpdateFxTracks: up to its power, then straight back down; at the motion's speed.
			Blend.UpdateTime(Dt);
			if (Blend.State == FNoolithBlend::Accrue)
			{
				Blend.Amount += Dt * Blend.AccrueRate * Blend.Power * Blend.Speed;
				if (Blend.Amount >= Blend.Power)
				{
					Blend.Amount = Blend.Power;
					Blend.State = FNoolithBlend::Falloff;
				}
			}
			else
			{
				Blend.Amount -= Dt * Blend.FalloffRate * Blend.Power * Blend.Speed;
				if (Blend.Amount <= 0.0f)
				{
					Blends.RemoveAt(I);
				}
			}
			continue;
		}
		if (Blend.State == FNoolithBlend::Accrue)
		{
			// CBlend::update_play
			Blend.Amount = FMath::Clamp(Blend.Amount + Dt * Blend.AccrueRate * Blend.Power, 0.0f, Blend.Power);
			Blend.UpdateTime(Dt);
		}
		else
		{
			// CBlend::update_falloff
			Blend.UpdateTime(Dt);
			Blend.Amount -= Dt * Blend.FalloffRate * Blend.Power;
			if (Blend.Amount <= 0.0f)
			{
				Blends.RemoveAt(I);
			}
		}
	}
	UpdateRootMotion();
	SyncProxy();
}

void UNoolithAnimInstance::UpdateRootMotion()
{
	if (RootBlendId == 0)
	{
		return;
	}
	const FNoolithBlend* Control = Blends.FindByPredicate([this](const FNoolithBlend& B) { return B.Id == RootBlendId; });
	AActor* Owner = GetOwningActor();
	const int32 Track = Control && Control->Tracks.IsValid() && Control->Tracks->IsValidIndex(0) ? (*Control->Tracks)[0] : INDEX_NONE;
	if (!Control || !Owner || Track == INDEX_NONE)
	{
		EndRootMotion(); // the motion is gone (BlendDestroy): the object stays where it got to
		return;
	}
	// animation_movement_controller::OnFrame: object = where it started x the root bone's pose.
	const FTransform Root = Control->Set->Sample(Control->Motion, Track, Control->Time);
	Owner->SetActorTransform(Root * RootStart, false, nullptr, ETeleportType::TeleportPhysics);
}

// ---- Models and sets ----------------------------------------------------------------------------

UNoolithSkeletalSubsystem* UNoolithSkeletalSubsystem::Get(const UObject* WorldContext)
{
	const UWorld* World = WorldContext ? WorldContext->GetWorld() : nullptr;
	const UGameInstance* GameInstance = World ? World->GetGameInstance() : nullptr;
	return GameInstance ? GameInstance->GetSubsystem<UNoolithSkeletalSubsystem>() : nullptr;
}

FString UNoolithSkeletalSubsystem::ModelKey(const FString& GamePath)
{
	FString Key = GamePath.ToLower().Replace(TEXT("\\"), TEXT("/")).TrimStartAndEnd();
	if (Key.EndsWith(TEXT(".ogf")) || Key.EndsWith(TEXT(".omf")) || Key.EndsWith(TEXT(".nmesh")))
	{
		Key = FPaths::GetBaseFilename(Key, false);
	}
	if (!Key.StartsWith(TEXT("meshes/")))
	{
		Key = TEXT("meshes/") + Key;
	}
	return Key;
}

const UNoolithSkeletalSubsystem::FModelInfo* UNoolithSkeletalSubsystem::FindModel(const FString& Model)
{
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	if (!Assets)
	{
		return nullptr;
	}
	const FString DataDir = Assets->GetGameDataDir();
	if (IndexFor != DataDir)
	{
		ClearCache();
		IndexFor = DataDir;
		FString Text;
		TSharedPtr<FJsonObject> Json;
		if (FFileHelper::LoadFileToString(Text, *FPaths::Combine(DataDir, TEXT("models.json"))) &&
			FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Text), Json) && Json.IsValid())
		{
			const TSharedPtr<FJsonObject>* List = nullptr;
			if (Json->TryGetObjectField(TEXT("models"), List))
			{
				for (const TPair<FString, TSharedPtr<FJsonValue>>& Pair : (*List)->Values)
				{
					const TSharedPtr<FJsonObject> Entry = Pair.Value->AsObject();
					FModelInfo& Info = Models.Add(Pair.Key.ToLower());
					Info.bSkinned = Entry.IsValid() && Entry->GetBoolField(TEXT("skinned"));
					if (Entry.IsValid())
					{
						Entry->TryGetStringField(TEXT("motions"), Info.MotionRefs);
					}
				}
			}
		}
		if (FFileHelper::LoadFileToString(Text, *FPaths::Combine(DataDir, TEXT("animations.json"))) &&
			FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Text), Json) && Json.IsValid())
		{
			const TSharedPtr<FJsonObject>* List = nullptr;
			if (Json->TryGetObjectField(TEXT("sets"), List))
			{
				for (const TPair<FString, TSharedPtr<FJsonValue>>& Pair : (*List)->Values)
				{
					AnimSetKeys.Add(Pair.Key.ToLower());
				}
			}
		}
	}
	return Models.Find(ModelKey(Model));
}

TSharedPtr<const FNoolithAnimSet> UNoolithSkeletalSubsystem::LoadSet(const FString& Key)
{
	if (const TSharedPtr<const FNoolithAnimSet>* Cached = SetCache.Find(Key))
	{
		return *Cached;
	}
	TSharedPtr<FNoolithAnimSet> Set;
	if (AnimSetKeys.Contains(Key))
	{
		Set = MakeShared<FNoolithAnimSet>();
		FString Error;
		const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
		if (!Assets || !Set->Load(FPaths::Combine(Assets->GetGameDataDir(), Key + TEXT(".nanim")), Error))
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: animations %s: %s"), *Key, *Error);
			Set.Reset();
		}
	}
	SetCache.Add(Key, Set);
	return Set;
}

TArray<TSharedPtr<const FNoolithAnimSet>> UNoolithSkeletalSubsystem::LoadAnimSets(const FString& Model)
{
	TArray<TSharedPtr<const FNoolithAnimSet>> Sets;
	const FModelInfo* Info = FindModel(Model);
	if (!Info)
	{
		return Sets;
	}
	// CKinematicsAnimated::Load: the referenced sets (OGF_S_MOTION_REFS) if there are any, else the
	// model's own motions; never both.
	TArray<FString> Refs;
	Info->MotionRefs.ParseIntoArray(Refs, TEXT(","), true);
	if (Refs.Num() == 0)
	{
		if (TSharedPtr<const FNoolithAnimSet> Own = LoadSet(ModelKey(Model)))
		{
			Sets.Add(Own);
		}
		return Sets;
	}
	for (const FString& Ref : Refs)
	{
		const FString Key = ModelKey(Ref);
		if (Key.Contains(TEXT("*")))
		{
			// "actors\\stalker_hero\\*.omf": every set the folder has, in name order (FS_FileSet).
			TArray<FString> Matches;
			for (const FString& SetKey : AnimSetKeys)
			{
				if (SetKey.MatchesWildcard(Key))
				{
					Matches.Add(SetKey);
				}
			}
			Matches.Sort();
			for (const FString& Match : Matches)
			{
				if (TSharedPtr<const FNoolithAnimSet> Set = LoadSet(Match))
				{
					Sets.Add(Set);
				}
			}
			continue;
		}
		if (TSharedPtr<const FNoolithAnimSet> Set = LoadSet(Key))
		{
			Sets.Add(Set);
		}
	}
	return Sets;
}

bool UNoolithSkeletalSubsystem::IsAnimated(const FString& Model)
{
	const FModelInfo* Info = FindModel(Model);
	return Info && Info->bSkinned && (!Info->MotionRefs.IsEmpty() || AnimSetKeys.Contains(ModelKey(Model)));
}

USkeletalMesh* UNoolithSkeletalSubsystem::LoadSkeletalMesh(const FString& Model, FString& OutError)
{
	const FString Key = ModelKey(Model);
	FindModel(Model); // (the caches are per game: this drops them when the game changes)
	if (const TObjectPtr<USkeletalMesh>* Cached = MeshCache.Find(Key))
	{
		return *Cached;
	}
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	if (!Assets)
	{
		OutError = TEXT("no asset subsystem");
		return nullptr;
	}
	FNoolithMeshData Data;
	if (!Data.LoadFromFile(FPaths::Combine(Assets->GetGameDataDir(), Key + TEXT(".nmesh")), OutError))
	{
		return nullptr;
	}
	TArray<UMaterialInterface*> Materials;
	for (const FNoolithMeshSection& Section : Data.Sections)
	{
		Materials.Add(Data.Materials.IsValidIndex(static_cast<int32>(Section.MaterialIndex)) ? Assets->GetMaterial(Data.Materials[Section.MaterialIndex]) : nullptr);
	}
	USkeletalMesh* Mesh = FNoolithSkeletalMeshBuilder::Build(Data, Materials, FPaths::GetBaseFilename(Key), this, OutError);
	if (Mesh)
	{
		MeshCache.Add(Key, Mesh);
	}
	return Mesh;
}

void UNoolithSkeletalSubsystem::ClearCache()
{
	Models.Reset();
	AnimSetKeys.Reset();
	SetCache.Reset();
	MeshCache.Reset();
	IndexFor.Reset();
}

// ---- Animated model -----------------------------------------------------------------------------

ANoolithAnimatedModel::ANoolithAnimatedModel()
{
	PrimaryActorTick.bCanEverTick = false;
	Mesh = CreateDefaultSubobject<USkeletalMeshComponent>(TEXT("Mesh"));
	Mesh->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Mesh->VisibilityBasedAnimTickOption = EVisibilityBasedAnimTickOption::OnlyTickPoseWhenRendered;
	SetRootComponent(Mesh);
}

FString ANoolithAnimatedModel::PickIdle(const TArray<TSharedPtr<const FNoolithAnimSet>>& Sets, int32 Part)
{
	// A stalker stands unarmed: legs norm_idle_0, torso norm_torso_0_idle_0, head head_idle_0;
	// monsters have a stand_idle; otherwise a motion of the partition marked idle or named so.
	static const TCHAR* Idles[] = {
		TEXT("norm_idle_0"), TEXT("norm_torso_0_idle_0"), TEXT("head_idle_0"), TEXT("stand_idle_0"), TEXT("stand_idle"),
		TEXT("idle_0_idle_0"), TEXT("idle_0"), TEXT("idle"), TEXT("norm_idle_1"), TEXT("stand_idle_1"), TEXT("idle_1"),
	};
	auto OnPart = [Part](const FNoolithMotion& M)
	{
		return (M.Flags & FNoolithMotion::Fx) == 0 && (M.PartOrBone == Part || M.PartOrBone == 0xFFFF);
	};
	// The sets last first, as Play finds motions (later references override earlier ones).
	for (const TCHAR* Name : Idles)
	{
		for (int32 S = Sets.Num() - 1; S >= 0; --S)
		{
			const int32 M = Sets[S].IsValid() ? Sets[S]->Find(Name) : INDEX_NONE;
			if (M != INDEX_NONE)
			{
				if (OnPart(Sets[S]->Motions[M]))
				{
					return Sets[S]->Motions[M].Name;
				}
				break; // the one Play would pick is on another partition
			}
		}
	}
	for (const int32 Pass : {0, 1, 2}) // marked idle, named idle, anything on the partition
	{
		for (int32 S = Sets.Num() - 1; S >= 0; --S)
		{
			if (!Sets[S].IsValid())
			{
				continue;
			}
			for (const FNoolithMotion& M : Sets[S]->Motions)
			{
				const bool bMatch = Pass == 0 ? (M.Flags & FNoolithMotion::Idle) != 0 : Pass == 1 ? M.Name.Contains(TEXT("idle")) : true;
				if (bMatch && OnPart(M))
				{
					return M.Name;
				}
			}
		}
	}
	return FString();
}

void ANoolithAnimatedModel::PlayIdle()
{
	UNoolithAnimInstance* Instance = Cast<UNoolithAnimInstance>(Mesh->GetAnimInstance());
	if (!Instance)
	{
		return;
	}
	TArray<FString> Started; // an idle on every partition is started once, not once per partition
	for (int32 Part = 0; Part < Instance->NumParts(); ++Part)
	{
		const FString Idle = PickIdle(Instance->GetAnimSets(), Part);
		if (!Idle.IsEmpty() && !Started.Contains(Idle))
		{
			Started.Add(Idle);
			Instance->Play(Idle);
		}
	}
}

bool ANoolithAnimatedModel::PlayMove(bool bRun)
{
	UNoolithAnimInstance* Instance = Cast<UNoolithAnimInstance>(Mesh->GetAnimInstance());
	if (!Instance)
	{
		return false;
	}
	// A stalker: the legs and the torso, each on its partition.
	if (Instance->Play(bRun ? TEXT("norm_run_fwd_0") : TEXT("norm_walk_fwd_0")))
	{
		Instance->Play(bRun ? TEXT("norm_torso_0_run_0") : TEXT("norm_torso_0_walk_0"));
		return true;
	}
	// A monster (CControlAnimationBase's eAnimWalkFwd, eAnimRun).
	static const TCHAR* const Runs[] = {TEXT("stand_run_fwd_0"), TEXT("stand_run_0"), TEXT("run_fwd_0"), TEXT("run_0")};
	static const TCHAR* const Walks[] = {TEXT("stand_walk_fwd_0"), TEXT("stand_walk_0"), TEXT("walk_fwd_0"), TEXT("walk_0")};
	for (int32 I = 0; I < static_cast<int32>(UE_ARRAY_COUNT(Runs)); ++I)
	{
		if (Instance->Play(bRun ? Runs[I] : Walks[I]))
		{
			return true;
		}
	}
	const TCHAR* Kind = bRun ? TEXT("run_fwd") : TEXT("walk_fwd");
	for (const TSharedPtr<const FNoolithAnimSet>& Set : Instance->GetAnimSets())
	{
		if (!Set.IsValid())
		{
			continue;
		}
		for (const FNoolithMotion& M : Set->Motions)
		{
			if ((M.Flags & FNoolithMotion::Fx) == 0 && M.Name.Contains(Kind) && Instance->Play(M.Name))
			{
				return true;
			}
		}
	}
	return false;
}

bool ANoolithAnimatedModel::PlayDeath()
{
	UNoolithAnimInstance* Instance = Cast<UNoolithAnimInstance>(Mesh->GetAnimInstance());
	if (!Instance)
	{
		return false;
	}
	// A stalker's norm_death_*, a monster's stand_die_* / death_*: the first one (sorted) the sets have.
	TArray<FString> Deaths;
	for (const TSharedPtr<const FNoolithAnimSet>& Set : Instance->GetAnimSets())
	{
		if (!Set.IsValid())
		{
			continue;
		}
		for (const FNoolithMotion& M : Set->Motions)
		{
			const FString Name = M.Name.ToLower();
			if ((M.Flags & FNoolithMotion::Fx) == 0 && (Name.Contains(TEXT("death")) || Name.Contains(TEXT("_die"))) &&
				!Name.Contains(TEXT("dead")))
			{
				Deaths.AddUnique(Name);
			}
		}
	}
	Deaths.Sort();
	for (const FString& Death : Deaths)
	{
		if (Instance->Play(Death))
		{
			return true;
		}
	}
	return false;
}

void ANoolithAnimatedModel::EnableHitBody(bool bAlive)
{
	if (!HitBody)
	{
		HitBody = NewObject<UCapsuleComponent>(this, TEXT("HitBody"));
		HitBody->SetupAttachment(Mesh);
		HitBody->RegisterComponent();
		// Around the model's bounds in its rest pose: as tall as it is, as wide as a body.
		const FBoxSphereBounds Bounds = Mesh->CalcBounds(FTransform::Identity);
		const float HalfHeight = FMath::Max(40.0f, static_cast<float>(Bounds.BoxExtent.Z));
		const float Radius = FMath::Clamp(static_cast<float>(FMath::Min(Bounds.BoxExtent.X, Bounds.BoxExtent.Y)), 20.0f, 60.0f);
		HitBody->SetCapsuleSize(Radius, FMath::Max(HalfHeight, Radius));
		HitBody->SetRelativeLocation(FVector(0.0f, 0.0f, static_cast<float>(Bounds.Origin.Z)));
		HitBody->SetCollisionObjectType(ECC_Pawn);
		HitBody->SetGenerateOverlapEvents(false);
	}
	HitBody->SetCollisionEnabled(ECollisionEnabled::QueryOnly);
	HitBody->SetCollisionResponseToAllChannels(bAlive ? ECR_Block : ECR_Ignore);
	HitBody->SetCollisionResponseToChannel(ECC_Visibility, ECR_Block);
	HitBody->SetCollisionResponseToChannel(ECC_Camera, ECR_Ignore);
	if (!bAlive)
	{
		// Lying down: a low body for the bullets.
		const float Radius = HitBody->GetUnscaledCapsuleRadius();
		HitBody->SetCapsuleSize(Radius, Radius);
		HitBody->SetRelativeLocation(FVector(0.0f, 0.0f, Radius));
	}
}

bool ANoolithAnimatedModel::Setup(const FString& Model, const FString& Motion)
{
	UNoolithSkeletalSubsystem* Skeletal = UNoolithSkeletalSubsystem::Get(this);
	FString Error;
	USkeletalMesh* SkeletalMesh = Skeletal ? Skeletal->LoadSkeletalMesh(Model, Error) : nullptr;
	if (!SkeletalMesh)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s: %s"), *Model, *Error);
		return false;
	}
	ModelName = Model;
	Mesh->SetSkeletalMeshAsset(SkeletalMesh);
	Mesh->SetAnimationMode(EAnimationMode::AnimationBlueprint);
	Mesh->SetAnimInstanceClass(UNoolithAnimInstance::StaticClass());
	if (UNoolithAnimInstance* Instance = Cast<UNoolithAnimInstance>(Mesh->GetAnimInstance()))
	{
		Instance->SetAnimSets(Skeletal->LoadAnimSets(Model));
		if (Motion.IsEmpty())
		{
			PlayIdle();
		}
		else if (!Instance->Play(Motion))
		{
			// X-Ray plays nothing then (ID_Cycle_Safe), and the game's own data asks for some (the burning
			// fuzz's spawns name an idle its models lack): one line per object, so Verbose.
			UE_LOG(LogNoolith, Verbose, TEXT("Noolith: %s has no motion %s"), *Model, *Motion);
			PlayIdle();
		}
	}
	return true;
}

bool ANoolithAnimatedModel::PlayMotion(const FString& Motion)
{
	UNoolithAnimInstance* Instance = Cast<UNoolithAnimInstance>(Mesh->GetAnimInstance());
	return Instance && Instance->Play(Motion);
}

// ---- Console ------------------------------------------------------------------------------------

static FAutoConsoleCommandWithWorldAndArgs GNoolithSpawnCharacter(
	TEXT("noolith.SpawnCharacter"),
	TEXT("noolith.SpawnCharacter <model> [motion] - place an animated model 3 m in front of the player, e.g. ")
	TEXT("noolith.SpawnCharacter actors/stalker_bandit/stalker_bandit_1 or monsters/flesh/flesh. Without a motion it plays its idle."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
		const APawn* Pawn = PC ? PC->GetPawn() : nullptr;
		if (!Pawn || Args.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Usage (while playing): noolith.SpawnCharacter <model> [motion]"));
			return;
		}
		const FRotator View(0.0f, PC->GetControlRotation().Yaw, 0.0f);
		const FVector Feet = Pawn->GetActorLocation() - FVector(0.0f, 0.0f, 90.0f);
		ANoolithAnimatedModel* Model = World->SpawnActor<ANoolithAnimatedModel>(Feet + View.Vector() * 300.0f, View + FRotator(0.0f, 180.0f, 0.0f));
		if (Model && !Model->Setup(Args[0], Args.Num() > 1 ? Args[1] : FString()))
		{
			Model->Destroy();
		}
	}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithPlayMotion(
	TEXT("noolith.PlayMotion"),
	TEXT("noolith.PlayMotion <motion> - play a motion on the animated models spawned with noolith.SpawnCharacter."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		if (!World || Args.Num() == 0)
		{
			return;
		}
		int32 Played = 0;
		for (TActorIterator<ANoolithAnimatedModel> It(World); It; ++It)
		{
			Played += It->PlayMotion(Args[0]) ? 1 : 0;
		}
		UE_LOG(LogNoolith, Display, TEXT("Noolith: %d models playing %s"), Played, *Args[0]);
	}));
