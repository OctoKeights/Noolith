// Editor-only: imports a converted level's meshes as saved static mesh assets with Nanite, to
// compare against the runtime-built level (frame rate, shadows, Lumen).
//
// Editor console (no Play needed):
//   noolith.ImportNanite <level> [game] [all]     e.g. noolith.ImportNanite zaton
// noolith.LoadLevel runs it by itself when a level isn't imported or was imported by an older
// version; only the meshes that are missing or out of date are imported again ('all': every mesh).
//
// Writes /Game/Converted/<game>/levels/<level>/*.uasset (Content/Converted, git-ignored: made from
// the player's game data, never committed or shipped). noolith.LoadLevel then uses these meshes
// instead of building them at runtime; set noolith.LevelNanite 0 to compare with runtime meshes.
// Meshes with translucent materials (glass, water) are imported without Nanite, which doesn't
// support translucency. Materials stay runtime material instances either way; each asset stores
// its sections' X-Ray materials (UNoolithMeshInfo) so loading doesn't read the .nmesh files.
// Collision cells are imported too, with complex collision cooked here instead of at load time.

#if WITH_EDITOR

#include "NoolithNaniteImport.h"
#include "NoolithLog.h"
#include "NoolithImportedAssets.h"
#include "NoolithMeshInfo.h"
#include "NoolithMeshLoader.h"
#include "NoolithProgress.h"
#include "NoolithSurfaces.h"
#include "NoolithData/GameMaterials.h"

#include "AssetRegistry/AssetRegistryModule.h"
#include "Dom/JsonObject.h"
#include "Editor.h"
#include "Engine/StaticMesh.h"
#include "PhysicsEngine/BodySetup.h"
#include "HAL/IConsoleManager.h"
#include "MeshDescription.h"
#include "Misc/FileHelper.h"
#include "Misc/PackageName.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"
#include "StaticMeshCompiler.h"
#include "UObject/Package.h"
#include "UObject/SavePackage.h"

namespace NoolithNaniteImport
{
	static FString ConsoleString(const TCHAR* Name)
	{
		IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(Name);
		return Var ? Var->GetString() : FString();
	}

	static FString GameDataDir(const FString& Game)
	{
		FString Root = ConsoleString(TEXT("noolith.DataRoot"));
		if (Root.IsEmpty())
		{
			Root = FPaths::Combine(FPaths::ProjectDir(), TEXT("ConvertedData"));
		}
		return FPaths::ConvertRelativePathToFull(FPaths::Combine(Root, Game));
	}

	struct FCounts
	{
		int32 Nanite = 0;
		int32 NoNanite = 0;
		int32 Collision = 0;
		int32 Failed = 0;
		int64 Triangles = 0;
	};

	/**
	 * Imports one level mesh file as a static mesh asset and saves it. bCollision: an invisible
	 * collision cell (no Nanite, no distance field, complex collision used as simple).
	 */
	static bool ImportMesh(const FString& Game, const FString& Level, const FString& LevelDir, const FString& File, bool bCollision,
		FCounts& Counts, FString& OutError)
	{
		FNoolithMeshData Data;
		if (!Data.LoadFromFile(FPaths::Combine(LevelDir, File), OutError))
		{
			return false;
		}
		if (bCollision)
		{
			// Bushes and grass are walk-through in the game: leave them out of the collision.
			static FString LoadedFor;
			static TSharedPtr<noolith::GameMaterialLibrary> Materials;
			if (LoadedFor != Game)
			{
				LoadedFor = Game;
				Materials = NoolithLoadGameMaterials(GameDataDir(Game));
			}
			if (Materials)
			{
				NoolithRemovePassableTriangles(Data, *Materials);
			}
			if (Data.Indices.Num() == 0)
			{
				return true; // nothing solid in this cell
			}
		}
		FMeshDescription Description;
		if (!FNoolithMeshLoader::FillMeshDescription(Data, Description, OutError))
		{
			return false;
		}
		bool bTranslucent = bCollision; // collision cells: no Nanite either
		for (const FNoolithMeshSection& Section : Data.Sections)
		{
			if (Data.Materials.IsValidIndex(static_cast<int32>(Section.MaterialIndex)) && Data.Materials[Section.MaterialIndex].Blend == 2)
			{
				bTranslucent = true;
			}
		}

		const FString PackageName = NoolithImportedAssets::LevelMeshPackage(Game, Level, File);
		const FString Name = FPackageName::GetShortName(PackageName);
		UPackage* Package = CreatePackage(*PackageName);
		if (FPackageName::DoesPackageExist(PackageName))
		{
			Package->FullyLoad(); // re-import over an existing asset
		}
		UStaticMesh* Mesh = FindObject<UStaticMesh>(Package, *Name);
		const bool bCreated = Mesh == nullptr;
		if (bCreated)
		{
			Mesh = NewObject<UStaticMesh>(Package, *Name, RF_Public | RF_Standalone | RF_Transactional);
		}
		Mesh->PreEditChange(nullptr);

		// Material slots stay empty: the level loader applies runtime material instances.
		Mesh->GetStaticMaterials().Reset();
		for (int32 i = 0; i < Data.Sections.Num(); ++i)
		{
			Mesh->GetStaticMaterials().Add(FStaticMaterial(nullptr, FNoolithMeshLoader::SlotName(i), FNoolithMeshLoader::SlotName(i)));
		}

		if (Mesh->GetNumSourceModels() == 0)
		{
			Mesh->AddSourceModel();
		}
		FStaticMeshSourceModel& Source = Mesh->GetSourceModel(0);
		Source.BuildSettings.bRecomputeNormals = false;   // keep the converter's normals and tangents
		Source.BuildSettings.bRecomputeTangents = false;
		Source.BuildSettings.bGenerateLightmapUVs = false; // UV1 is X-Ray's lightmap UV
		Source.BuildSettings.bRemoveDegenerates = true;
		Source.BuildSettings.bUseFullPrecisionUVs = true;
		if (bCollision)
		{
			Source.BuildSettings.DistanceFieldResolutionScale = 0.0f; // never drawn
		}
		Mesh->CreateMeshDescription(0, MoveTemp(Description));
		Mesh->CommitMeshDescription(0);

		Mesh->NaniteSettings.bEnabled = !bTranslucent; // UE 5.6: public property, no accessors

		if (bCollision)
		{
			Mesh->CreateBodySetup();
			Mesh->GetBodySetup()->CollisionTraceFlag = CTF_UseComplexAsSimple;
		}

		// The sections' X-Ray materials, for the runtime material instances.
		Mesh->RemoveUserDataOfClass(UNoolithMeshInfo::StaticClass());
		UNoolithMeshInfo* Info = NewObject<UNoolithMeshInfo>(Mesh, NAME_None, RF_Public | RF_Transactional);
		Info->ImportVersion = UNoolithMeshInfo::CurrentVersion;
		for (const FNoolithMeshSection& Section : Data.Sections)
		{
			FNoolithSectionMaterial& Material = Info->Sections.AddDefaulted_GetRef();
			if (Data.Materials.IsValidIndex(static_cast<int32>(Section.MaterialIndex)))
			{
				const FNoolithMeshMaterial& XrayMaterial = Data.Materials[Section.MaterialIndex];
				Material.Shader = XrayMaterial.Shader;
				Material.Textures = XrayMaterial.Textures;
				Material.Blend = static_cast<int32>(XrayMaterial.Blend);
				Material.Flags = static_cast<int32>(XrayMaterial.Flags);
			}
		}
		Mesh->AddAssetUserData(Info);

		Mesh->Build(true);
		TArray<UStaticMesh*> Meshes;
		Meshes.Add(Mesh);
		FStaticMeshCompilingManager::Get().FinishCompilation(Meshes);
		Mesh->PostEditChange();

		if (bCreated)
		{
			FAssetRegistryModule::AssetCreated(Mesh);
		}
		Package->MarkPackageDirty();
		const FString FileName = FPackageName::LongPackageNameToFilename(PackageName, FPackageName::GetAssetPackageExtension());
		FSavePackageArgs Args;
		Args.TopLevelFlags = RF_Public | RF_Standalone;
		if (!UPackage::SavePackage(Package, Mesh, *FileName, Args))
		{
			OutError = TEXT("couldn't save ") + FileName;
			return false;
		}

		++(bCollision ? Counts.Collision : (bTranslucent ? Counts.NoNanite : Counts.Nanite));
		Counts.Triangles += Data.Indices.Num() / 3;
		return true;
	}

	/** The level's mesh files: (file, is a collision cell). False if there's no converted level. */
	static bool LevelFiles(const FString& Game, const FString& Level, TArray<TPair<FString, bool>>& Out)
	{
		const FString LevelDir = FPaths::Combine(GameDataDir(Game), TEXT("levels"), Level);
		FString JsonText;
		TSharedPtr<FJsonObject> Json;
		if (!FFileHelper::LoadFileToString(JsonText, *FPaths::Combine(LevelDir, TEXT("level.json"))) ||
			!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(JsonText), Json) || !Json.IsValid())
		{
			return false;
		}
		const TArray<TSharedPtr<FJsonValue>>* Cells = nullptr;
		const TArray<TSharedPtr<FJsonValue>>* Trees = nullptr;
		const TArray<TSharedPtr<FJsonValue>>* Collision = nullptr;
		for (const TArray<TSharedPtr<FJsonValue>>* List : {Json->TryGetArrayField(TEXT("cells"), Cells) ? Cells : nullptr,
			Json->TryGetArrayField(TEXT("trees"), Trees) ? Trees : nullptr})
		{
			for (int32 i = 0; List && i < List->Num(); ++i)
			{
				const TSharedPtr<FJsonObject>* Object = nullptr;
				FString Mesh;
				if ((*List)[i]->TryGetObject(Object) && (*Object)->TryGetStringField(TEXT("mesh"), Mesh))
				{
					Out.Emplace(Mesh, false);
				}
			}
		}
		if (Json->TryGetArrayField(TEXT("collision"), Collision))
		{
			for (const TSharedPtr<FJsonValue>& Value : *Collision)
			{
				Out.Emplace(Value->AsString(), true);
			}
		}
		return true;
	}

	/** The mesh's asset exists and was imported by an importer still current for its kind. */
	static bool IsMeshCurrent(const FString& Game, const FString& Level, const FString& File, bool bCollision)
	{
		const FString PackageName = NoolithImportedAssets::LevelMeshPackage(Game, Level, File);
		if (!FPackageName::DoesPackageExist(PackageName))
		{
			return false;
		}
		UStaticMesh* Mesh = LoadObject<UStaticMesh>(nullptr, *NoolithImportedAssets::ObjectPath(PackageName), nullptr, LOAD_NoWarn | LOAD_Quiet);
		const UNoolithMeshInfo* Info = Mesh ? Mesh->GetAssetUserData<UNoolithMeshInfo>() : nullptr;
		return Info && Info->ImportVersion >= UNoolithMeshInfo::RequiredVersion(bCollision);
	}

	bool IsUpToDate(const FString& Game, const FString& Level)
	{
		TArray<TPair<FString, bool>> Files;
		if (!LevelFiles(Game, Level, Files) || Files.Num() == 0)
		{
			return false;
		}
		for (const TPair<FString, bool>& File : Files)
		{
			if (!IsMeshCurrent(Game, Level, File.Key, File.Value))
			{
				return false;
			}
		}
		return true;
	}

	bool StartImport(const FString& Game, const FString& Level, bool bAll)
	{
		const FString LevelDir = FPaths::Combine(GameDataDir(Game), TEXT("levels"), Level);
		TArray<TPair<FString, bool>> Files;
		if (!LevelFiles(Game, Level, Files))
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s/level.json not found or invalid. Convert %s first (noolith.Convert %s)."), *LevelDir, *Game, *Game);
			return false;
		}

		TSharedRef<FCounts> Counts = MakeShared<FCounts>();
		TArray<FNoolithWorkItem> Work;
		for (const TPair<FString, bool>& File : Files)
		{
			if (!bAll && IsMeshCurrent(Game, Level, File.Key, File.Value))
			{
				continue;
			}
			const FString Name = File.Key;
			const bool bCollision = File.Value;
			Work.Add({bCollision ? TEXT("collision") : TEXT("geometry"), [Game, Level, LevelDir, Name, bCollision, Counts]()
			{
				FString Error;
				if (!ImportMesh(Game, Level, LevelDir, Name, bCollision, *Counts, Error))
				{
					++Counts->Failed;
					UE_LOG(LogNoolith, Warning, TEXT("  %s: %s"), *Name, *Error);
				}
			}});
		}
		if (Work.Num() == 0)
		{
			return true;
		}

		// One mesh per frame: Nanite and distance field builds take a while each.
		const bool bWhole = Work.Num() == Files.Num();
		FNoolithProgress::RunOnGameThread(FString::Printf(TEXT("%s %s (%s) with Nanite"), bWhole ? TEXT("Importing") : TEXT("Updating"), *Level, *Game), MoveTemp(Work),
			[Counts]()
		{
			return FString::Printf(TEXT("%d meshes with Nanite, %d without (translucent), %d collision cells, %d failed, %lld triangles."),
				Counts->Nanite, Counts->NoNanite, Counts->Collision, Counts->Failed, Counts->Triangles);
		}, nullptr, 0.0);
		return true;
	}

	static void Import(const TArray<FString>& Args)
	{
		if (Args.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Usage: noolith.ImportNanite <level> [game] [all], e.g. noolith.ImportNanite zaton"));
			return;
		}
		const FString Level = Args[0].ToLower();
		const FString Game = Args.Num() > 1 && !Args[1].Equals(TEXT("all"), ESearchCase::IgnoreCase) ? Args[1].ToLower() : ConsoleString(TEXT("noolith.Game")).ToLower();
		const bool bAll = Args.Num() > 1 && Args.Last().Equals(TEXT("all"), ESearchCase::IgnoreCase);
		StartImport(Game, Level, bAll);
	}
}

static FAutoConsoleCommand GNoolithImportNanite(
	TEXT("noolith.ImportNanite"),
	TEXT("Editor only: noolith.ImportNanite <level> [game] [all] - import a converted level's missing or out-of-date meshes (all: every one) as Nanite assets in /Game/Converted. noolith.LoadLevel does this by itself."),
	FConsoleCommandWithArgsDelegate::CreateStatic(&NoolithNaniteImport::Import));

#endif // WITH_EDITOR
