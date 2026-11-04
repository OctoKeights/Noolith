#include "NoolithAssetSubsystem.h"
#include "Noolith.h"
#include "NoolithDebugHUD.h"
#include "NoolithLevelActor.h"
#include "NoolithMeshLoader.h"
#include "NoolithProgress.h"
#include "NoolithTextureLoader.h"

#include "Components/StaticMeshComponent.h"
#include "Dom/JsonObject.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/StaticMesh.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/Texture.h"
#include "Engine/World.h"
#include "GameFramework/Pawn.h"
#include "GameFramework/PlayerController.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "Materials/Material.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

static TAutoConsoleVariable<FString> CVarNoolithDataRoot(
	TEXT("noolith.DataRoot"),
	TEXT(""),
	TEXT("Folder holding converted game data. Empty = <Project>/ConvertedData."));

static TAutoConsoleVariable<FString> CVarNoolithGame(
	TEXT("noolith.Game"),
	TEXT("cop_original"),
	TEXT("Converted game to use: soc|cs|cop followed by _original or _ee."));

static TAutoConsoleVariable<float> CVarNoolithShininess(
	TEXT("noolith.Shininess"),
	0.5f,
	TEXT("Strength of reflections/highlights on converted materials (1 = the base materials' values). Applies immediately."));

static TAutoConsoleVariable<float> CVarNoolithGroundShininess(
	TEXT("noolith.GroundShininess"),
	0.0f,
	TEXT("Strength of highlights on the ground (terrain, grnd_* textures): 0 = fully matte. Applies immediately."));

namespace
{
	/** Terrain and ground surfaces: the level's terrain shader/textures and the grnd_* textures. */
	bool IsGround(const FNoolithMeshMaterial& Material)
	{
		const FString Shader = Material.Shader.ToLower();
		const FString Textures = Material.Textures.ToLower().Replace(TEXT("\\"), TEXT("/"));
		return Shader.Contains(TEXT("terrain")) || Shader.Contains(TEXT("earth")) ||
			Textures.Contains(TEXT("terrain")) || Textures.StartsWith(TEXT("textures/grnd/")) || Textures.StartsWith(TEXT("grnd/"));
	}

	void RefreshAllShininess(IConsoleVariable*)
	{
		if (!GEngine)
		{
			return;
		}
		for (const FWorldContext& Context : GEngine->GetWorldContexts())
		{
			if (UGameInstance* GameInstance = Context.OwningGameInstance)
			{
				if (UNoolithAssetSubsystem* Assets = GameInstance->GetSubsystem<UNoolithAssetSubsystem>())
				{
					Assets->RefreshShininess();
				}
			}
		}
	}

	struct FRegisterShininessCallbacks
	{
		FRegisterShininessCallbacks()
		{
			CVarNoolithShininess.AsVariable()->SetOnChangedCallback(FConsoleVariableDelegate::CreateStatic(&RefreshAllShininess));
			CVarNoolithGroundShininess.AsVariable()->SetOnChangedCallback(FConsoleVariableDelegate::CreateStatic(&RefreshAllShininess));
		}
	} GRegisterShininessCallbacks;
}

void UNoolithAssetSubsystem::ApplyShininess(UMaterialInstanceDynamic* Instance, bool bGround) const
{
	// The base materials' defaults (NoolithMaterialBuilder): specular 0.25 / 0.75 (matte / glossy),
	// 0.5 without a bump map; roughness 0.6 / 0.3. Shininess scales the specular; the ground also
	// gets rougher as its shininess goes to 0.
	const float Scale = FMath::Max(0.0f, bGround ? CVarNoolithGroundShininess.GetValueOnGameThread() : CVarNoolithShininess.GetValueOnGameThread());
	Instance->SetScalarParameterValue(TEXT("SpecularMatte"), 0.25f * Scale);
	Instance->SetScalarParameterValue(TEXT("SpecularGlossy"), 0.75f * Scale);
	Instance->SetScalarParameterValue(TEXT("SpecularNoBump"), 0.5f * Scale);
	if (bGround)
	{
		const float Shine = FMath::Clamp(Scale, 0.0f, 1.0f);
		Instance->SetScalarParameterValue(TEXT("RoughnessMatte"), FMath::Lerp(1.0f, 0.6f, Shine));
		Instance->SetScalarParameterValue(TEXT("RoughnessGlossy"), FMath::Lerp(1.0f, 0.3f, Shine));
	}
}

void UNoolithAssetSubsystem::RefreshShininess()
{
	for (const TPair<FString, TObjectPtr<UMaterialInterface>>& Pair : MaterialCache)
	{
		if (UMaterialInstanceDynamic* Instance = Cast<UMaterialInstanceDynamic>(Pair.Value))
		{
			ApplyShininess(Instance, GroundMaterials.Contains(Instance));
		}
	}
}

UNoolithAssetSubsystem* UNoolithAssetSubsystem::Get(const UObject* WorldContextObject)
{
	const UWorld* World = WorldContextObject ? WorldContextObject->GetWorld() : nullptr;
	const UGameInstance* GameInstance = World ? World->GetGameInstance() : nullptr;
	return GameInstance ? GameInstance->GetSubsystem<UNoolithAssetSubsystem>() : nullptr;
}

FString UNoolithAssetSubsystem::GetGameDataDir() const
{
	FString Root = CVarNoolithDataRoot.GetValueOnGameThread();
	if (Root.IsEmpty())
	{
		Root = FPaths::Combine(FPaths::ProjectDir(), TEXT("ConvertedData"));
	}
	return FPaths::ConvertRelativePathToFull(FPaths::Combine(Root, CVarNoolithGame.GetValueOnGameThread()));
}

FString UNoolithAssetSubsystem::NormalizeTexturePath(const FString& GamePath)
{
	FString Path = GamePath.ToLower();
	Path.ReplaceInline(TEXT("\\"), TEXT("/"));
	Path.TrimStartAndEndInline();
	while (Path.StartsWith(TEXT("/")))
	{
		Path.RightChopInline(1);
	}
	if (Path.EndsWith(TEXT(".dds")) || Path.EndsWith(TEXT(".ntex")))
	{
		Path = FPaths::GetBaseFilename(Path, false);
	}
	if (!Path.StartsWith(TEXT("textures/")) && !Path.StartsWith(TEXT("levels/")))
	{
		Path = TEXT("textures/") + Path;
	}
	return Path;
}

// ---- Textures ---------------------------------------------------------------------------------

UTexture* UNoolithAssetSubsystem::LoadTexture(const FString& GamePath)
{
	FString Error;
	UTexture* Texture = TryLoadTexture(GamePath, Error);
	if (!Texture)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Texture %s: %s"), *GamePath, *Error);
	}
	return Texture;
}

UTexture* UNoolithAssetSubsystem::TryLoadTexture(const FString& GamePath, FString& OutError)
{
	const FString Key = NormalizeTexturePath(GamePath);
	if (const TObjectPtr<UTexture>* Cached = TextureCache.Find(Key))
	{
		return *Cached;
	}

	const FString File = FPaths::Combine(GetGameDataDir(), Key + TEXT(".ntex"));
	UTexture* Texture = FNoolithTextureLoader::LoadFromFile(File, OutError, this);
	if (Texture)
	{
		TextureCache.Add(Key, Texture);
	}
	return Texture;
}

void UNoolithAssetSubsystem::LoadTextureIndex()
{
	const FString Dir = GetGameDataDir();
	if (TextureIndexDir == Dir)
	{
		return;
	}
	TextureIndexDir = Dir;
	BumpOfTexture.Reset();

	FString Text;
	if (!FFileHelper::LoadFileToString(Text, *FPaths::Combine(Dir, TEXT("textures.json"))))
	{
		return;
	}
	TSharedPtr<FJsonObject> Json;
	if (!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Text), Json) || !Json.IsValid())
	{
		UE_LOG(LogNoolith, Warning, TEXT("textures.json is not valid JSON"));
		return;
	}
	const TSharedPtr<FJsonObject>* Textures = nullptr;
	if (Json->TryGetObjectField(TEXT("textures"), Textures))
	{
		for (const auto& Pair : (*Textures)->Values)
		{
			const TSharedPtr<FJsonObject> Entry = Pair.Value->AsObject();
			FString Bump;
			if (Entry.IsValid() && Entry->TryGetStringField(TEXT("bump"), Bump))
			{
				BumpOfTexture.Add(Pair.Key, Bump);
			}
		}
	}
}

FString UNoolithAssetSubsystem::FindBumpTexture(const FString& TextureKey)
{
	LoadTextureIndex();
	const FString* Bump = BumpOfTexture.Find(TextureKey);
	return Bump ? *Bump : FString();
}

// ---- Materials --------------------------------------------------------------------------------

UMaterialInterface* UNoolithAssetSubsystem::GetBaseMaterial(uint32 Blend)
{
	if (BaseMaterials.Num() == 0)
	{
		static const TCHAR* Paths[] = {
			TEXT("/Game/Noolith/Materials/M_NoolithOpaque.M_NoolithOpaque"),
			TEXT("/Game/Noolith/Materials/M_NoolithMasked.M_NoolithMasked"),
			TEXT("/Game/Noolith/Materials/M_NoolithTranslucent.M_NoolithTranslucent"),
		};
		for (const TCHAR* Path : Paths)
		{
			UMaterialInterface* Material = LoadObject<UMaterialInterface>(nullptr, Path);
			if (!Material)
			{
				if (!bWarnedMissingBaseMaterials)
				{
					UE_LOG(LogNoolith, Warning, TEXT("Base material %s is missing. Run noolith.CreateBaseMaterials in the editor once."), Path);
					bWarnedMissingBaseMaterials = true;
				}
				Material = UMaterial::GetDefaultMaterial(MD_Surface);
			}
			BaseMaterials.Add(Material);
		}
	}
	return BaseMaterials[FMath::Min<uint32>(Blend, 2)];
}

UMaterialInterface* UNoolithAssetSubsystem::GetMaterial(const FNoolithMeshMaterial& Material)
{
	const FString Key = FString::Printf(TEXT("%s|%s|%u|%u"), *Material.Shader, *Material.Textures, Material.Blend, Material.Flags);
	if (const TObjectPtr<UMaterialInterface>* Cached = MaterialCache.Find(Key))
	{
		return *Cached;
	}

	UMaterialInterface* Base = GetBaseMaterial(Material.Blend);
	UMaterialInstanceDynamic* Instance = UMaterialInstanceDynamic::Create(Base, this);

	TArray<FString> Textures;
	Material.Textures.ParseIntoArray(Textures, TEXT(","), true);
	if (Textures.Num() > 0)
	{
		const FString BaseKey = NormalizeTexturePath(Textures[0]);
		if (UTexture* BaseTexture = LoadTexture(BaseKey))
		{
			Instance->SetTextureParameterValue(TEXT("Base"), BaseTexture);
		}

		const FString BumpKey = FindBumpTexture(BaseKey);
		if (!BumpKey.IsEmpty())
		{
			FString Error;
			UTexture* Bump = TryLoadTexture(BumpKey, Error);
			UTexture* BumpX = TryLoadTexture(BumpKey + TEXT("#"), Error);
			if (Bump && BumpX)
			{
				Instance->SetTextureParameterValue(TEXT("Bump"), Bump);
				Instance->SetTextureParameterValue(TEXT("BumpX"), BumpX);
				Instance->SetScalarParameterValue(TEXT("UseBump"), 1.0f);
			}
		}
	}

	const bool bGround = IsGround(Material);
	if (bGround)
	{
		GroundMaterials.Add(Instance);
	}
	ApplyShininess(Instance, bGround);

	MaterialCache.Add(Key, Instance);
	return Instance;
}

// ---- Meshes -----------------------------------------------------------------------------------

UStaticMesh* UNoolithAssetSubsystem::LoadModel(const FString& GamePath)
{
	FString Path = GamePath.ToLower();
	Path.ReplaceInline(TEXT("\\"), TEXT("/"));
	if (Path.EndsWith(TEXT(".ogf")))
	{
		Path = FPaths::GetBaseFilename(Path, false);
	}
	if (!Path.StartsWith(TEXT("meshes/")) && !Path.StartsWith(TEXT("levels/")))
	{
		Path = TEXT("meshes/") + Path;
	}
	FString Error;
	UStaticMesh* Mesh = LoadMesh(Path, Error);
	if (!Mesh)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Model %s: %s"), *GamePath, *Error);
	}
	return Mesh;
}

UStaticMesh* UNoolithAssetSubsystem::LoadMesh(const FString& RelativePath, FString& OutError)
{
	FString Key = RelativePath.ToLower();
	Key.ReplaceInline(TEXT("\\"), TEXT("/"));
	if (!Key.EndsWith(TEXT(".nmesh")))
	{
		Key += TEXT(".nmesh");
	}
	if (const TObjectPtr<UStaticMesh>* Cached = MeshCache.Find(Key))
	{
		return *Cached;
	}

	FNoolithMeshData Data;
	if (!Data.LoadFromFile(FPaths::Combine(GetGameDataDir(), Key), OutError))
	{
		return nullptr;
	}

	TArray<UMaterialInterface*> Materials;
	for (const FNoolithMeshMaterial& Material : Data.Materials)
	{
		Materials.Add(GetMaterial(Material));
	}

	UStaticMesh* Mesh = FNoolithMeshLoader::BuildStaticMesh(Data, Materials, FPaths::GetBaseFilename(Key), this, OutError);
	if (Mesh)
	{
		MeshCache.Add(Key, Mesh);
	}
	return Mesh;
}

void UNoolithAssetSubsystem::ClearCache()
{
	TextureCache.Empty();
	MeshCache.Empty();
	MaterialCache.Empty();
	GroundMaterials.Empty();
	BaseMaterials.Empty();
	BumpOfTexture.Empty();
	TextureIndexDir.Reset();
}

// ---- Console commands ---------------------------------------------------------------------------

namespace
{
	APawn* GetPlayerPawn(UWorld* World)
	{
		APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
		return PC ? PC->GetPawn() : nullptr;
	}
}

static FAutoConsoleCommandWithWorldAndArgs GNoolithShowTexture(
	TEXT("noolith.ShowTexture"),
	TEXT("noolith.ShowTexture <path> [alpha] - show a converted texture on screen, e.g. \"wood/wood_board1\" or \"levels/zaton/lmap#1_1\". Add 'alpha' to blend by alpha."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World);
		APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
		ANoolithDebugHUD* HUD = PC ? Cast<ANoolithDebugHUD>(PC->GetHUD()) : nullptr;
		if (!Assets || !HUD)
		{
			UE_LOG(LogNoolith, Warning, TEXT("noolith.ShowTexture needs a running game (Play in Editor) using NoolithGameMode."));
			return;
		}
		if (Args.Num() == 0)
		{
			HUD->ShowTexture(nullptr, FString(), false);
			return;
		}

		FString Error;
		UTexture* Texture = Assets->TryLoadTexture(Args[0], Error);
		if (!Texture)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Texture %s: %s"), *Args[0], *Error);
			return;
		}
		const bool bAlpha = Args.Num() > 1 && Args[1].Equals(TEXT("alpha"), ESearchCase::IgnoreCase);
		HUD->ShowTexture(Texture, UNoolithAssetSubsystem::NormalizeTexturePath(Args[0]), bAlpha);
	}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithTestTextures(
	TEXT("noolith.TestTextures"),
	TEXT("noolith.TestTextures [filter] - load every converted texture (optionally only paths containing filter) and report failures."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World);
		if (!Assets)
		{
			UE_LOG(LogNoolith, Warning, TEXT("noolith.TestTextures needs a running game (Play in Editor)."));
			return;
		}

		const FString Dir = Assets->GetGameDataDir();
		TArray<FString> Files;
		IFileManager::Get().FindFilesRecursive(Files, *Dir, TEXT("*.ntex"), true, false);
		if (Files.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("No .ntex files found in %s. Convert the game first (noolith.Convert)."), *Dir);
			return;
		}
		const FString Filter = Args.Num() > 0 ? Args[0].ToLower() : FString();

		struct FCounts
		{
			int32 Loaded = 0, Failed = 0, Skipped = 0;
		};
		TSharedRef<FCounts> Counts = MakeShared<FCounts>();
		TWeakObjectPtr<UNoolithAssetSubsystem> WeakAssets(Assets);

		TArray<FNoolithWorkItem> Work;
		for (const FString& File : Files)
		{
			FString Relative = File;
			FPaths::MakePathRelativeTo(Relative, *(Dir / TEXT("")));
			if (!Filter.IsEmpty() && !Relative.ToLower().Contains(Filter))
			{
				continue;
			}
			Work.Add({TEXT("textures"), [WeakAssets, Counts, Relative]()
			{
				UNoolithAssetSubsystem* A = WeakAssets.Get();
				FString Error;
				if (A && A->TryLoadTexture(Relative, Error))
				{
					++Counts->Loaded;
				}
				else if (Error.Contains(TEXT("not supported yet")))
				{
					++Counts->Skipped;
				}
				else
				{
					++Counts->Failed;
					UE_LOG(LogNoolith, Warning, TEXT("  FAILED %s: %s"), *Relative, *Error);
				}
			}});
		}
		FNoolithProgress::RunOnGameThread(TEXT("Testing textures"), MoveTemp(Work), [Counts]()
		{
			return FString::Printf(TEXT("%d loaded, %d failed, %d skipped (cube/volume)"), Counts->Loaded, Counts->Failed, Counts->Skipped);
		}, Assets);
	}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithSpawnModel(
	TEXT("noolith.SpawnModel"),
	TEXT("noolith.SpawnModel <path> - place a converted model 3 m in front of the player, e.g. \"dynamics/weapons/wpn_lr300/wpn_lr300\"."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World);
		APawn* Pawn = GetPlayerPawn(World);
		if (!Assets || !Pawn || Args.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Usage (in a running game): noolith.SpawnModel <path>"));
			return;
		}
		UStaticMesh* Mesh = Assets->LoadModel(Args[0]);
		if (!Mesh)
		{
			return;
		}
		const FVector Location = Pawn->GetActorLocation() + Pawn->GetControlRotation().Vector() * 300.0f;
		AStaticMeshActor* Actor = World->SpawnActor<AStaticMeshActor>(Location, FRotator(0.0f, Pawn->GetControlRotation().Yaw + 180.0f, 0.0f));
		if (Actor)
		{
			Actor->SetMobility(EComponentMobility::Movable);
			Actor->GetStaticMeshComponent()->SetStaticMesh(Mesh);
			UE_LOG(LogNoolith, Display, TEXT("Spawned %s (%d triangles)"), *Args[0], Mesh->GetNumTriangles(0));
		}
	}));

static FAutoConsoleCommandWithWorld GNoolithListLevels(
	TEXT("noolith.ListLevels"),
	TEXT("List the converted levels for the selected game."),
	FConsoleCommandWithWorldDelegate::CreateLambda([](UWorld* World)
	{
		UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World);
		if (!Assets)
		{
			return;
		}
		TArray<FString> Dirs;
		IFileManager::Get().FindFiles(Dirs, *(FPaths::Combine(Assets->GetGameDataDir(), TEXT("levels")) / TEXT("*")), false, true);
		for (const FString& Dir : Dirs)
		{
			UE_LOG(LogNoolith, Display, TEXT("  %s"), *Dir);
		}
		UE_LOG(LogNoolith, Display, TEXT("%d levels in %s"), Dirs.Num(), *Assets->GetGameDataDir());
	}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithLoadLevel(
	TEXT("noolith.LoadLevel"),
	TEXT("noolith.LoadLevel <name> - build a converted level (e.g. zaton) at the world origin and move the player into it."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		if (!World || Args.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Usage (in a running game): noolith.LoadLevel <name>"));
			return;
		}
		ANoolithLevelActor* Level = World->SpawnActor<ANoolithLevelActor>();
		FString Error;
		// Builds over several frames with progress; the player is moved in once it's done.
		const bool bStarted = Level && Level->BuildLevel(Args[0], Error, [](ANoolithLevelActor& Built)
		{
			if (APawn* Pawn = GetPlayerPawn(Built.GetWorld()))
			{
				const FBox Bounds = Built.GetLevelBounds();
				if (Bounds.IsValid)
				{
					Pawn->SetActorLocation(Bounds.GetCenter() + FVector(0.0f, 0.0f, Bounds.GetExtent().Z * 0.5f), false, nullptr, ETeleportType::TeleportPhysics);
				}
			}
		});
		if (!bStarted)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Level %s: %s"), *Args[0], *Error);
			if (Level)
			{
				Level->Destroy();
			}
		}
	}));

static FAutoConsoleCommandWithWorld GNoolithClearCache(
	TEXT("noolith.ClearCache"),
	TEXT("Release every cached converted asset."),
	FConsoleCommandWithWorldDelegate::CreateLambda([](UWorld* World)
	{
		if (UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World))
		{
			Assets->ClearCache();
		}
	}));
