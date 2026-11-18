#include "NoolithAssetSubsystem.h"
#include "Engine/Texture2D.h"
#include "NoolithImportedAssets.h"
#include "NoolithCharacter.h"
#include "NoolithConversion.h"
#include "NoolithLog.h"
#include "NoolithDebugHUD.h"
#include "NoolithEnvironment.h"
#include "NoolithLevelActor.h"
#include "NoolithMeshLoader.h"
#include "NoolithNaniteImport.h"
#include "NoolithSkeletal.h"
#include "NoolithPhysics.h"
#include "NoolithProgress.h"
#include "NoolithScripting.h"
#include "NoolithSettings.h"
#include "NoolithTextureLoader.h"
#include "NoolithData/Conversion.h"

#include "Components/StaticMeshComponent.h"
#include "Containers/Ticker.h"
#include "Dom/JsonObject.h"
#include "Engine/Engine.h"
#include "Engine/GameInstance.h"
#include "Engine/StaticMesh.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/Texture.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/Controller.h"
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

static TAutoConsoleVariable<int32> CVarNoolithImportedTextures(
	TEXT("noolith.ImportedTextures"),
	1,
	TEXT("Use textures imported in the editor with noolith.ImportTextures when they exist (they stream; 0 = always load .ntex files)."));

static TAutoConsoleVariable<FString> CVarNoolithDataRoot(
	TEXT("noolith.DataRoot"),
	TEXT(""),
	TEXT("Folder holding converted game data. Empty = <Project>/ConvertedData (a packaged game: next to the game if there, else %LOCALAPPDATA%/Noolith/ConvertedData)."));

static TAutoConsoleVariable<FString> CVarNoolithGame(
	TEXT("noolith.Game"),
	TEXT("cop_original"),
	TEXT("Converted game to use: soc|cs|cop followed by _original or _ee, or anomaly."));

static TAutoConsoleVariable<float> CVarNoolithTerrainDetailScale(
	TEXT("noolith.TerrainDetailScale"),
	1.0f,
	TEXT("Multiplier on how often the terrain's detail textures repeat (higher = smaller, finer detail). Applies to levels loaded afterwards."));

static TAutoConsoleVariable<float> CVarNoolithShininess(
	TEXT("noolith.Shininess"),
	0.5f,
	TEXT("Strength of reflections/highlights on converted materials (1 = the base materials' values). Applies immediately."));

static TAutoConsoleVariable<float> CVarNoolithGroundShininess(
	TEXT("noolith.GroundShininess"),
	0.0f,
	TEXT("Strength of highlights on the ground (terrain, grnd_* textures): 0 = fully matte. Applies immediately."));

static TAutoConsoleVariable<int32> CVarNoolithMatte(
	TEXT("noolith.Matte"),
	1,
	TEXT("Test: no highlights or reflections on any converted surface (specular 0, fully rough), whatever the shininess settings. ")
	TEXT("Water and glass keep theirs. 0 = use noolith.Shininess / noolith.GroundShininess. Applies immediately."));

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
			CVarNoolithMatte.AsVariable()->SetOnChangedCallback(FConsoleVariableDelegate::CreateStatic(&RefreshAllShininess));
		}
	} GRegisterShininessCallbacks;
}

void UNoolithAssetSubsystem::ApplyShininess(UMaterialInstanceDynamic* Instance, bool bGround) const
{
	// The base materials' defaults (NoolithMaterialBuilder): specular 0.2 / 0.5 (matte / glossy),
	// without a bump map 0.35 (0.1 for leaves and other alpha-tested surfaces, whose normals don't
	// follow their shape); roughness 0.6 / 0.4. Shininess scales the specular; the ground also gets
	// rougher as its shininess goes to 0.
	const bool bMatte = CVarNoolithMatte.GetValueOnGameThread() != 0;
	const float Scale = bMatte ? 0.0f : FMath::Max(0.0f, bGround ? CVarNoolithGroundShininess.GetValueOnGameThread() : CVarNoolithShininess.GetValueOnGameThread());
	const UMaterialInterface* Parent = Instance->Parent;
	const bool bMasked = Parent && Parent->GetBlendMode() == BLEND_Masked;
	Instance->SetScalarParameterValue(TEXT("SpecularMatte"), 0.2f * Scale);
	Instance->SetScalarParameterValue(TEXT("SpecularGlossy"), 0.5f * Scale);
	Instance->SetScalarParameterValue(TEXT("SpecularNoBump"), (bMasked ? 0.1f : 0.35f) * Scale);
	if (bMatte)
	{
		Instance->SetScalarParameterValue(TEXT("RoughnessMatte"), 1.0f);
		Instance->SetScalarParameterValue(TEXT("RoughnessGlossy"), 1.0f);
	}
	else if (bGround)
	{
		const float Shine = FMath::Clamp(Scale, 0.0f, 1.0f);
		Instance->SetScalarParameterValue(TEXT("RoughnessMatte"), FMath::Lerp(1.0f, 0.6f, Shine));
		Instance->SetScalarParameterValue(TEXT("RoughnessGlossy"), FMath::Lerp(1.0f, 0.4f, Shine));
	}
	else
	{
		Instance->SetScalarParameterValue(TEXT("RoughnessMatte"), 0.6f); // the base materials' defaults
		Instance->SetScalarParameterValue(TEXT("RoughnessGlossy"), 0.4f);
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
		Root = NoolithDefaultDataRoot();
	}
	return FPaths::ConvertRelativePathToFull(FPaths::Combine(Root, CVarNoolithGame.GetValueOnGameThread()));
}

FString UNoolithAssetSubsystem::NormalizeTexturePath(const FString& GamePath)
{
	FString Path = GamePath.ToLower();
	// A shader's textures are a list, one per stage (CResourceManager::Create, _ParseList):
	// "pfx\pfx_anomaly_1,pfx\pfx_dist4". The first is the one drawn.
	int32 Comma = INDEX_NONE;
	if (Path.FindChar(TEXT(','), Comma))
	{
		Path.LeftInline(Comma);
	}
	Path.ReplaceInline(TEXT("\\"), TEXT("/"));
	Path.TrimStartAndEndInline();
	while (Path.StartsWith(TEXT("/")))
	{
		Path.RightChopInline(1);
	}
	// fix_texture_name: X-Ray drops these extensions (particles name some textures ".bmp").
	if (Path.EndsWith(TEXT(".dds")) || Path.EndsWith(TEXT(".tga")) || Path.EndsWith(TEXT(".bmp")) || Path.EndsWith(TEXT(".ogm")) ||
		Path.EndsWith(TEXT(".ntex")))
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
	const bool bReported = MissingTextures.Contains(NormalizeTexturePath(GamePath));
	UTexture* Texture = TryLoadTexture(GamePath, Error);
	if (!Texture && !bReported)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Texture %s: %s"), *GamePath, *Error);
	}
	return Texture;
}

void UNoolithAssetSubsystem::SyncCacheWithGame()
{
	// Cache keys are game paths ("textures/wood/wood_board1"), the same in every game: the caches
	// belong to the game folder they were filled from.
	const FString Dir = GetGameDataDir();
	if (Dir != CacheDir)
	{
		ClearCache();
		CacheDir = Dir;
	}
}

UTexture* UNoolithAssetSubsystem::TryLoadTexture(const FString& GamePath, FString& OutError)
{
	SyncCacheWithGame();
	const FString Key = NormalizeTexturePath(GamePath);
	if (const TObjectPtr<UTexture>* Cached = TextureCache.Find(Key))
	{
		return *Cached;
	}
	const FNoolithLoadTimer Timer(TEXT("texture: read and create"));

	// Imported in the editor (noolith.ImportTextures): a real texture asset, streamed by Unreal.
	if (CVarNoolithImportedTextures.GetValueOnGameThread() != 0)
	{
		FString Game;
		static IConsoleVariable* const GameVar = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.Game"));
		if (GameVar)
		{
			Game = GameVar->GetString();
		}
		const FString Package = NoolithImportedAssets::TexturePackage(Game, Key);
		if (FPackageName::DoesPackageExist(Package))
		{
			if (UTexture* Imported = LoadObject<UTexture>(nullptr, *NoolithImportedAssets::ObjectPath(Package)))
			{
				TextureCache.Add(Key, Imported);
				if (FLevelKeys* Level = LoadingLevelKeys())
				{
					Level->Textures.Add(Key);
				}
				UsedTextures.FindOrAdd(GetGameDataDir()).Add(Key);
				return Imported;
			}
		}
	}

	if (MissingTextures.Contains(Key))
	{
		OutError = TEXT("not in the converted data");
		return nullptr;
	}
	const FString File = FPaths::Combine(GetGameDataDir(), Key + TEXT(".ntex"));
	if (!IFileManager::Get().FileExists(*File))
	{
		// A lookup that may well miss (a terrain mask tried in the level first) mustn't make the
		// file system warn; the caller reports it if it matters, once.
		MissingTextures.Add(Key);
		OutError = TEXT("cannot read ") + File;
		return nullptr;
	}
	UTexture* Texture = FNoolithTextureLoader::LoadFromFile(File, OutError, this);
	if (Texture)
	{
		TextureCache.Add(Key, Texture);
		if (FLevelKeys* Level = LoadingLevelKeys())
		{
			Level->Textures.Add(Key);
		}
		if (Texture->IsA<UTexture2D>())
		{
			UsedTextures.FindOrAdd(GetGameDataDir()).Add(Key);
		}
	}
	return Texture;
}

void UNoolithAssetSubsystem::SaveUsedTextures()
{
	for (const TPair<FString, TSet<FString>>& Pair : UsedTextures)
	{
		// Merge with what earlier sessions recorded.
		const FString File = FPaths::Combine(Pair.Key, TEXT("textures_used.txt"));
		TArray<FString> Lines;
		FFileHelper::LoadFileToStringArray(Lines, *File);
		TSet<FString> All(Lines);
		const int32 Before = All.Num();
		All.Append(Pair.Value);
		if (All.Num() != Before)
		{
			TArray<FString> Sorted = All.Array();
			Sorted.Sort();
			FFileHelper::SaveStringArrayToFile(Sorted, *File);
		}
	}
}

void UNoolithAssetSubsystem::Deinitialize()
{
	SaveUsedTextures();
	Super::Deinitialize();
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
	DetailScaleOf.Reset();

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
			double DetailScale = 0.0;
			if (Entry.IsValid() && Entry->TryGetNumberField(TEXT("detailScale"), DetailScale) && DetailScale > 0.0)
			{
				DetailScaleOf.Add(Pair.Key, static_cast<float>(DetailScale));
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

void UNoolithAssetSubsystem::LoadShaderIndex()
{
	const FString Dir = GetGameDataDir();
	if (ShaderIndexDir == Dir)
	{
		return;
	}
	ShaderIndexDir = Dir;
	TerrainShaders.Reset();

	// shaders.xr (copied as is by the converter) holds the engine shaders' blender settings. X-Ray's
	// terrain blender, BmmD (CLSID "BmmDold " stored reversed), keeps the detail textures of the
	// terrain mask's channels as texture properties "R2-R", "R2-G", "R2-B", "R2-A" (Blender_BmmD.cpp).
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(Dir, TEXT("shaders.xr"))))
	{
		return;
	}
	static const uint8 Clsid[8] = {' ', 'd', 'l', 'o', 'D', 'm', 'm', 'B'};
	auto Find = [&Bytes](const uint8* Pattern, int32 Length, int32 From, int32 To) -> int32
	{
		for (int32 i = FMath::Max(0, From); i + Length <= To; ++i)
		{
			if (FMemory::Memcmp(&Bytes[i], Pattern, Length) == 0)
			{
				return i;
			}
		}
		return INDEX_NONE;
	};
	auto ReadString = [&Bytes](int32 At, int32 MaxLength) -> FString
	{
		FString Out;
		for (int32 i = At; i < Bytes.Num() && i < At + MaxLength && Bytes[i] != 0; ++i)
		{
			Out.AppendChar(static_cast<TCHAR>(Bytes[i]));
		}
		return Out;
	};
	// Defaults of CBlender_BmmD (Shadow of Chernobyl's shaders.xr predates the R2 properties).
	static const TCHAR* Defaults[4] = {TEXT("detail\\detail_grnd_grass"), TEXT("detail\\detail_grnd_asphalt"), TEXT("detail\\detail_grnd_earth"), TEXT("detail\\detail_grnd_yantar")};
	static const char* Props[4] = {"R2-R", "R2-G", "R2-B", "R2-A"};

	int32 At = Find(Clsid, 8, 0, Bytes.Num());
	while (At != INDEX_NONE)
	{
		const int32 Next = Find(Clsid, 8, At + 8, Bytes.Num());
		const int32 End = FMath::Min(Next == INDEX_NONE ? Bytes.Num() : Next, At + 4096);
		const FString Name = ReadString(At + 8, 128).ToLower();
		FTerrainShader Shader;
		for (int32 c = 0; c < 4; ++c)
		{
			const int32 Prop = Find(reinterpret_cast<const uint8*>(Props[c]), 5, At, End); // includes the terminating zero
			const FString Value = Prop != INDEX_NONE ? ReadString(Prop + 5, 64) : FString();
			Shader.Detail[c] = Value.IsEmpty() || Value == TEXT("$null") ? FString(Defaults[c]) : Value;
		}
		if (!Name.IsEmpty())
		{
			TerrainShaders.Add(Name, Shader);
		}
		At = Next;
	}
	UE_LOG(LogNoolith, Log, TEXT("Noolith: %d terrain shaders in shaders.xr"), TerrainShaders.Num());
}

UMaterialInterface* UNoolithAssetSubsystem::MakeTerrainMaterial(const FNoolithMeshMaterial& Material, const FTerrainShader& Shader, const FString& BaseKey)
{
	UMaterialInterface* Base = LoadObject<UMaterialInterface>(nullptr, TEXT("/Game/Noolith/Materials/M_NoolithTerrain.M_NoolithTerrain"));
	if (!Base)
	{
		return nullptr;
	}
	UMaterialInstanceDynamic* Instance = UMaterialInstanceDynamic::Create(Base, this);
	FString Error;
	if (UTexture* Texture = TryLoadTexture(BaseKey, Error))
	{
		Instance->SetTextureParameterValue(TEXT("Base"), Texture);
	}

	// Mask: the base texture's name + "_mask", looked up like X-Ray does: in the level, then in textures\.
	FString Relative = BaseKey;
	if (BaseKey.StartsWith(TEXT("levels/")))
	{
		const int32 Slash = BaseKey.Find(TEXT("/"), ESearchCase::CaseSensitive, ESearchDir::FromStart, 7);
		Relative = Slash != INDEX_NONE ? BaseKey.Mid(Slash + 1) : BaseKey;
	}
	else if (BaseKey.StartsWith(TEXT("textures/")))
	{
		Relative = BaseKey.Mid(9);
	}
	UTexture* Mask = TryLoadTexture(BaseKey + TEXT("_mask"), Error);
	if (!Mask)
	{
		Mask = TryLoadTexture(TEXT("textures/") + Relative + TEXT("_mask"), Error);
	}
	if (Mask)
	{
		Instance->SetTextureParameterValue(TEXT("Mask"), Mask);
	}

	// The four detail textures and their bump maps, tiled by the base texture's detail scale.
	static const TCHAR* Channels[4] = {TEXT("R"), TEXT("G"), TEXT("B"), TEXT("A")};
	bool bAllBumps = true;
	for (int32 c = 0; c < 4; ++c)
	{
		const FString DetailKey = NormalizeTexturePath(Shader.Detail[c]);
		if (UTexture* Detail = TryLoadTexture(DetailKey, Error))
		{
			Instance->SetTextureParameterValue(*FString::Printf(TEXT("Detail%s"), Channels[c]), Detail);
		}
		UTexture* Bump = TryLoadTexture(DetailKey + TEXT("_bump"), Error);
		if (Bump)
		{
			Instance->SetTextureParameterValue(*FString::Printf(TEXT("DetailBump%s"), Channels[c]), Bump);
		}
		bAllBumps &= Bump != nullptr;
	}
	Instance->SetScalarParameterValue(TEXT("UseDetailBump"), bAllBumps ? 1.0f : 0.0f);

	LoadTextureIndex();
	const float* Scale = DetailScaleOf.Find(BaseKey);
	if (!Scale)
	{
		Scale = DetailScaleOf.Find(TEXT("textures/") + Relative);
	}
	Instance->SetScalarParameterValue(TEXT("DetailScale"), (Scale ? *Scale : 64.0f) * CVarNoolithTerrainDetailScale.GetValueOnGameThread());

	GroundMaterials.Add(Instance);
	ApplyShininess(Instance, true);
	return Instance;
}

UMaterialInterface* UNoolithAssetSubsystem::GetMaterial(const FNoolithMeshMaterial& Material)
{
	SyncCacheWithGame();
	const FString Key = FString::Printf(TEXT("%s|%s|%u|%u"), *Material.Shader, *Material.Textures, Material.Blend, Material.Flags);
	if (const TObjectPtr<UMaterialInterface>* Cached = MaterialCache.Find(Key))
	{
		return *Cached;
	}

	// Terrain: X-Ray blends four detail textures by the terrain mask (Blender_BmmD).
	LoadShaderIndex();
	if (const FTerrainShader* Terrain = TerrainShaders.Find(Material.Shader.ToLower()))
	{
		TArray<FString> TerrainTextures;
		Material.Textures.ParseIntoArray(TerrainTextures, TEXT(","), true);
		if (TerrainTextures.Num() > 0)
		{
			if (UMaterialInterface* TerrainMaterial = MakeTerrainMaterial(Material, *Terrain, NormalizeTexturePath(TerrainTextures[0])))
			{
				MaterialCache.Add(Key, TerrainMaterial);
				if (FLevelKeys* Level = LoadingLevelKeys())
				{
					Level->Materials.Add(Key);
				}
				return TerrainMaterial;
			}
		}
	}

	UMaterialInterface* Base = GetBaseMaterial(Material.Blend);
	// Water and glass get their own materials (reflective, see-through), when they've been created.
	if (Material.Blend == 2)
	{
		const FString Shader = Material.Shader.ToLower();
		const FString Texture = Material.Textures.ToLower();
		const bool bWater = Shader.Contains(TEXT("water")) || Texture.StartsWith(TEXT("textures/water/"));
		const bool bGlass = !bWater && (Shader.Contains(TEXT("glass")) || Shader.Contains(TEXT("window")) || Texture.Contains(TEXT("glass")) || Shader.Contains(TEXT("lens")));
		if (bWater || bGlass)
		{
			const TCHAR* Path = bWater ? TEXT("/Game/Noolith/Materials/M_NoolithWater.M_NoolithWater") : TEXT("/Game/Noolith/Materials/M_NoolithGlass.M_NoolithGlass");
			if (UMaterialInterface* Special = LoadObject<UMaterialInterface>(nullptr, Path, nullptr, LOAD_NoWarn | LOAD_Quiet))
			{
				Base = Special;
			}
		}
	}
	// Leaves (X-Ray's flora shaders, "flora\leaf_wave"; "trees\..." in the older games) let the sun
	// through: without that the side of a bush or crown turned from the sun is black.
	else if (Material.Blend == 1)
	{
		const FString Shader = Material.Shader.ToLower();
		if (Shader.StartsWith(TEXT("flora\\leaf")) || Shader.StartsWith(TEXT("flora/leaf")) || Shader.StartsWith(TEXT("trees\\")) || Shader.StartsWith(TEXT("trees/")))
		{
			if (UMaterialInterface* Foliage = LoadObject<UMaterialInterface>(nullptr, TEXT("/Game/Noolith/Materials/M_NoolithFoliage.M_NoolithFoliage"), nullptr, LOAD_NoWarn | LOAD_Quiet))
			{
				Base = Foliage;
			}
		}
	}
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
	if (FLevelKeys* Level = LoadingLevelKeys())
	{
		Level->Materials.Add(Key);
	}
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

UStaticMesh* UNoolithAssetSubsystem::LoadMesh(const FString& RelativePath, FString& OutError, const FNoolithPreparedMesh* Prepared)
{
	SyncCacheWithGame();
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
	if (Prepared && !Prepared->Error.IsEmpty())
	{
		OutError = Prepared->Error;
		return nullptr;
	}

	FNoolithMeshData Loaded;
	if (!Prepared)
	{
		const FNoolithLoadTimer Timer(TEXT("mesh: read .nmesh"));
		if (!Loaded.LoadFromFile(FPaths::Combine(GetGameDataDir(), Key), OutError))
		{
			return nullptr;
		}
	}
	const FNoolithMeshData& Data = Prepared ? Prepared->Data : Loaded;

	TArray<UMaterialInterface*> Materials;
	{
		const FNoolithLoadTimer Timer(TEXT("mesh: materials (textures included)"));
		for (const FNoolithMeshMaterial& Material : Data.Materials)
		{
			Materials.Add(GetMaterial(Material));
		}
	}

	UStaticMesh* Mesh = Prepared
		? FNoolithMeshLoader::BuildStaticMesh(Data, Prepared->Description, Materials, FPaths::GetBaseFilename(Key), this, OutError)
		: FNoolithMeshLoader::BuildStaticMesh(Data, Materials, FPaths::GetBaseFilename(Key), this, OutError);
	if (Mesh)
	{
		MeshCache.Add(Key, Mesh);
		if (FLevelKeys* Level = LoadingLevelKeys())
		{
			Level->Meshes.Add(Key);
		}
	}
	return Mesh;
}

void UNoolithAssetSubsystem::ClearCache()
{
	TextureCache.Empty();
	MissingTextures.Empty();
	MeshCache.Empty();
	MaterialCache.Empty();
	GroundMaterials.Empty();
	TerrainShaders.Reset();
	ShaderIndexDir.Reset();
	BaseMaterials.Empty();
	BumpOfTexture.Empty();
	TextureIndexDir.Reset();
	LevelKeys.Reset();
	CacheDir.Reset();
}

void UNoolithAssetSubsystem::BeginLevelLoads(const FString& LevelName)
{
	LoadingLevel = LevelName.ToLower();
}

void UNoolithAssetSubsystem::EndLevelLoads()
{
	LoadingLevel.Reset();
}

void UNoolithAssetSubsystem::ReleaseLevel(const FString& LevelName)
{
	FLevelKeys Keys;
	if (!LevelKeys.RemoveAndCopyValue(LevelName.ToLower(), Keys))
	{
		return;
	}
	// Only the caches let go: whatever still uses one of these objects keeps it alive, and the
	// garbage collector frees the rest.
	for (const FString& Key : Keys.Textures)
	{
		TextureCache.Remove(Key);
	}
	for (const FString& Key : Keys.Meshes)
	{
		MeshCache.Remove(Key);
	}
	for (const FString& Key : Keys.Materials)
	{
		TObjectPtr<UMaterialInterface> Material;
		if (MaterialCache.RemoveAndCopyValue(Key, Material))
		{
			if (UMaterialInstanceDynamic* Instance = Cast<UMaterialInstanceDynamic>(Material))
			{
				GroundMaterials.Remove(Instance);
			}
		}
	}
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
			Actor->Tags.Add(TEXT("Noolith"));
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
	TEXT("noolith.LoadLevel [game] <level> - load a converted level and move the player into it, replacing the current one, ")
	TEXT("e.g. noolith.LoadLevel zaton or noolith.LoadLevel soc_original l01_escape. Outside Play it runs noolith.Test <game> <level>. noolith.Levels lists them."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		if (Args.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Usage: noolith.LoadLevel [game] <level>, e.g. noolith.LoadLevel zaton or noolith.LoadLevel soc_original l01_escape. noolith.Levels lists them."));
			return;
		}
		IConsoleVariable* GameVar = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.Game"));
		const FString CurrentGame = GameVar ? GameVar->GetString().ToLower() : FString();
		const FString Game = (Args.Num() > 1 ? Args[0] : CurrentGame).ToLower();
		const FString LevelName = Args.Last().ToLower();

		UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World);
		if (!World || !World->IsGameWorld() || !Assets)
		{
			// Not playing: prepare and start it like noolith.Test (editor only).
			GEngine->Exec(nullptr, *FString::Printf(TEXT("noolith.Test %s %s"), *Game, *LevelName));
			return;
		}

		// Converted data missing, made by an older converter or from the install before a patch or
		// mod changed it: convert the game again first (in the background, progress on screen), then
		// load the level. Tried once per game and session: if the conversion fails or finds no
		// install, the level loads from the data there is.
		const FString GameDir = FPaths::Combine(FPaths::GetPath(Assets->GetGameDataDir()), Game);
		bool bSourceChanged = false;
		const ENoolithDataState DataState = NoolithGetDataState(GameDir, true, &bSourceChanged);
		static TSet<FString> ConvertTried;
		if (DataState != ENoolithDataState::Current && !ConvertTried.Contains(Game))
		{
			if (!NoolithIsConverting())
			{
				ConvertTried.Add(Game);
				if (bSourceChanged)
				{
					UE_LOG(LogNoolith, Display, TEXT("Noolith: %s's game files changed since it was converted (a patch or a mod); converting it again."), *Game);
				}
				// Outdated data: only the steps whose output changed since (or that didn't finish).
				const FString OutdatedSteps = DataState == ENoolithDataState::Outdated ? NoolithGetOutdatedSteps(GameDir, true) : FString();
				GEngine->Exec(World, *(TEXT("noolith.Convert ") + Game + (OutdatedSteps.IsEmpty() ? FString() : TEXT(" steps=") + OutdatedSteps)));
			}
			if (NoolithIsConverting()) // ours, or another one to wait for first
			{
				const TWeakObjectPtr<UWorld> WeakWorld(World);
				const FString Command = FString::Printf(TEXT("noolith.LoadLevel %s %s"), *Game, *LevelName);
				FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([WeakWorld, Command, GameDir, Game](float) -> bool
				{
					if (NoolithIsConverting())
					{
						return true; // keep waiting
					}
					if (UWorld* Played = WeakWorld.Get())
					{
						if (UNoolithAssetSubsystem* Subsystem = UNoolithAssetSubsystem::Get(Played))
						{
							Subsystem->ClearCache(); // textures and meshes may have changed
						}
						if (ConvertTried.Contains(Game) && NoolithGetDataState(GameDir, true) == ENoolithDataState::Outdated)
						{
							UE_LOG(LogNoolith, Display, TEXT("Noolith: %s couldn't be converted again; loading the data an older version converted."), *Game);
						}
						GEngine->Exec(Played, *Command);
					}
					return false;
				}), 0.5f);
				return;
			}
		}

		// Converted data from before a step existed or changed: animation sets without their
		// partitions (animations.json version 1), no bone physics (physics.json missing or older).
		// Convert those parts again (a minute or so, in the background), then load. Once per game
		// and session.
		{
			static TSet<FString> RefreshTried;
			auto JsonVersion = [&GameDir](const TCHAR* File) -> double
			{
				// The version is near the top of the file: only its start is read (physics.json is large).
				const TUniquePtr<FArchive> Reader(IFileManager::Get().CreateFileReader(*FPaths::Combine(GameDir, File), FILEREAD_Silent));
				if (!Reader)
				{
					return -1.0; // missing
				}
				TArray<ANSICHAR> Bytes;
				Bytes.SetNumZeroed(static_cast<int32>(FMath::Min<int64>(Reader->TotalSize(), 256)) + 1);
				Reader->Serialize(Bytes.GetData(), Bytes.Num() - 1);
				const FString Head(Bytes.GetData());
				const int32 At = Head.Find(TEXT("\"version\":"));
				return At == INDEX_NONE ? 0.0 : FCString::Atod(*Head.Mid(At + 10).TrimStart());
			};
			TArray<FString> Steps;
			const double AnimVersion = JsonVersion(TEXT("animations.json"));
			if (AnimVersion >= 0.0 && AnimVersion < 2.0)
			{
				Steps.Add(TEXT("animations"));
			}
			if (JsonVersion(TEXT("models.json")) >= 0.0 && JsonVersion(TEXT("physics.json")) < noolith::kPhysicsVersion)
			{
				Steps.Add(TEXT("physics"));
			}
			// (Not for data that couldn't be converted again above: that conversion would fail the same way.)
			if (Steps.Num() > 0 && DataState == ENoolithDataState::Current && !RefreshTried.Contains(Game) && !NoolithIsConverting())
			{
				RefreshTried.Add(Game);
				GEngine->Exec(World, *(TEXT("noolith.Convert ") + Game + TEXT(" steps=") + FString::Join(Steps, TEXT(","))));
				if (NoolithIsConverting())
				{
					const TWeakObjectPtr<UWorld> WeakWorld(World);
					const FString Command = FString::Printf(TEXT("noolith.LoadLevel %s %s"), *Game, *LevelName);
					FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([WeakWorld, Command](float) -> bool
					{
						if (NoolithIsConverting())
						{
							return true;
						}
						if (UWorld* Played = WeakWorld.Get())
						{
							if (UNoolithSkeletalSubsystem* Skeletal = UNoolithSkeletalSubsystem::Get(Played))
							{
								Skeletal->ClearCache();
							}
							if (UNoolithPhysicsSubsystem* Physics = UNoolithPhysicsSubsystem::Get(Played))
							{
								Physics->ClearCache();
							}
							GEngine->Exec(Played, *Command);
						}
						return false;
					}), 0.5f);
					return;
				}
			}
		}

#if WITH_EDITOR
		// In the editor with noolith.LevelNanite 1, levels are drawn from Nanite assets: import what's
		// missing or out of date first (in the background, progress on screen), then load. Tried
		// once per level and session, so a failing import still lets the level load (runtime meshes).
		IConsoleVariable* NaniteVar = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.LevelNanite"));
		static TSet<FString> ImportTried;
		const FString ImportKey = Game + TEXT("/") + LevelName;
		if (GIsEditor && (!NaniteVar || NaniteVar->GetInt() != 0) && !ImportTried.Contains(ImportKey))
		{
			if (FNoolithProgress::IsAnyRunning() || !NoolithNaniteImport::IsUpToDate(Game, LevelName))
			{
				const bool bWaitOnly = FNoolithProgress::IsAnyRunning(); // something else first (another import)
				if (!bWaitOnly)
				{
					ImportTried.Add(ImportKey);
					UE_LOG(LogNoolith, Display, TEXT("Noolith: preparing %s (%s) with Nanite before loading it; this happens once."), *LevelName, *Game);
				}
				if (bWaitOnly || NoolithNaniteImport::StartImport(Game, LevelName, false))
				{
					const TWeakObjectPtr<UWorld> WeakWorld(World);
					const FString Command = FString::Printf(TEXT("noolith.LoadLevel %s %s"), *Game, *LevelName);
					FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([WeakWorld, Command](float) -> bool
					{
						if (FNoolithProgress::IsAnyRunning())
						{
							return true; // keep waiting
						}
						if (UWorld* Played = WeakWorld.Get())
						{
							GEngine->Exec(Played, *Command);
						}
						return false;
					}), 0.5f);
					return;
				}
			}
		}
#endif

		// Replace the current level (its lamps go with it); switch game if asked. The player is held
		// out of the world until the new one is built under it.
		if (ANoolithCharacter* Player = ANoolithCharacter::GetLocal(World))
		{
			Player->WaitForLevel();
		}
		if (UNoolithScriptSubsystem* Scripts = UNoolithScriptSubsystem::Get(World))
		{
			Scripts->LevelUnloading();
		}
		for (TActorIterator<ANoolithLevelActor> It(World); It; ++It)
		{
			It->Destroy();
		}
		if (Game != CurrentGame && GameVar)
		{
			// (The caches follow the game by themselves: see SyncCacheWithGame.)
			GameVar->Set(*Game, FNoolithSettings::SetBy);
		}

		ANoolithLevelActor* Level = World->SpawnActor<ANoolithLevelActor>();
		FString Error;
		// Builds over several frames with progress; the player is moved in once it's done.
		const bool bStarted = Level && Level->BuildLevel(LevelName, Error, [](ANoolithLevelActor& Built)
		{
			FVector Start;
			float Yaw = 0.0f;
			UNoolithAssetSubsystem* BuiltAssets = UNoolithAssetSubsystem::Get(Built.GetWorld());
			UNoolithAssetSubsystem::FNextStart Saved;
			const bool bSaved = BuiltAssets && BuiltAssets->TakeNextStart(Saved);
			if (bSaved)
			{
				// A saved game: its time of day and weather, and the player where it was saved.
				if (UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(Built.GetWorld()))
				{
					if (Saved.TimeOfDay >= 0.0f)
					{
						Environment->SetTimeOfDay(Saved.TimeOfDay);
					}
					if (!Saved.Weather.IsEmpty())
					{
						Environment->SetWeather(Saved.Weather);
					}
				}
			}
			const FNoolithLoadTimer PlaceTimer(TEXT("end: place the player and start the game (scripts included)"));
			if (ANoolithCharacter* Player = ANoolithCharacter::GetLocal(Built.GetWorld()))
			{
				if (bSaved)
				{
					Player->PlaceAt(Saved.Feet, Saved.View.Yaw);
					if (AController* Controller = Player->GetController())
					{
						Controller->SetControlRotation(FRotator(Saved.View.Pitch, Saved.View.Yaw, 0.0f));
					}
				}
				else if (Built.GetPlayerStart(Start, Yaw))
				{
					Player->PlaceAt(Start, Yaw); // where the game starts the player
				}
				else
				{
					Player->PlaceInLevel(Built.GetLevelBounds()); // onto the ground near the middle
				}
			}
			else if (APawn* Pawn = GetPlayerPawn(Built.GetWorld()))
			{
				const FBox Bounds = Built.GetLevelBounds();
				if (Bounds.IsValid)
				{
					Pawn->SetActorLocation(Bounds.GetCenter() + FVector(0.0f, 0.0f, Bounds.GetExtent().Z * 0.5f), false, nullptr, ETeleportType::TeleportPhysics);
				}
			}
			// The game's scripts start a game on the level, with the actor bound to its script.
			if (UNoolithScriptSubsystem* Scripts = UNoolithScriptSubsystem::Get(Built.GetWorld()))
			{
				const FNoolithLoadTimer ScriptTimer(TEXT("end: scripts start the game (LevelStarted)"));
				Scripts->LevelStarted(Built.GetLevelName());
			}
		});
		if (!bStarted)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Level %s (%s): %s"), *LevelName, *Game, *Error);
			if (Level)
			{
				Level->Destroy();
			}
		}
	}));

void UNoolithAssetSubsystem::SetNextStart(const FVector& Feet, const FRotator& View, float TimeOfDay, const FString& Weather)
{
	FNextStart Start;
	Start.Feet = Feet;
	Start.View = View;
	Start.TimeOfDay = TimeOfDay;
	Start.Weather = Weather;
	NextStart = Start;
}

bool UNoolithAssetSubsystem::TakeNextStart(FNextStart& Out)
{
	if (!NextStart.IsSet())
	{
		return false;
	}
	Out = NextStart.GetValue();
	NextStart.Reset();
	return true;
}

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
