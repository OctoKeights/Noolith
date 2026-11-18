// Editor-only: imports converted textures as texture assets, so Unreal streams them (loads only
// the mips the camera needs, and drops them again) instead of the runtime .ntex textures, which are
// always fully in memory.
//
// Editor console (no Play needed):
//   noolith.ImportTextures [game] [all] [reimport]
//
// Which textures: the ones the game has used so far (each Play records them in
// <ConvertedData>/<game>/textures_used.txt), or with "all" every 2D texture of the game (slow: many
// thousands). Writes /Game/Converted/<game>/textures/... (git-ignored, like the Nanite meshes).
// The game then loads the imported assets (noolith.ImportedTextures 1, the default).

#if WITH_EDITOR

#include "NoolithLog.h"
#include "NoolithImportedAssets.h"
#include "NoolithProgress.h"
#include "NoolithText.h"

#include "noolith.h"

#include <memory>

#include "AssetRegistry/AssetRegistryModule.h"
#include "Editor.h"
#include "Engine/Texture2D.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "Misc/FileHelper.h"
#include "Misc/PackageName.h"
#include "Misc/Paths.h"
#include "UObject/Package.h"
#include "UObject/SavePackage.h"

namespace NoolithTextureImport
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
		int32 Imported = 0;
		int32 Skipped = 0;
		int32 Failed = 0;
	};

	static bool ImportTexture(const FString& Game, const FString& DataDir, const FString& Key, FString& OutError)
	{
		TArray<uint8> Bytes;
		if (!FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(DataDir, Key + TEXT(".ntex"))))
		{
			OutError = TEXT("no .ntex file");
			return false;
		}
		const std::unique_ptr<NoolithTexture, decltype(&noolith_texture_free)> Decoded(
			noolith_texture_decode_ntex(NoolithStr{reinterpret_cast<const char*>(Bytes.GetData()), static_cast<size_t>(Bytes.Num())}), &noolith_texture_free);
		NoolithTextureInfo Info;
		const uint8_t* Bgra = Decoded && noolith_texture_info(Decoded.get(), &Info) ? noolith_texture_bgra(Decoded.get(), nullptr) : nullptr;
		if (!Bgra)
		{
			OutError = NoolithToString(noolith_last_error());
			return false;
		}

		const FString PackageName = NoolithImportedAssets::TexturePackage(Game, Key);
		const FString Name = FPackageName::GetShortName(PackageName);
		UPackage* Package = CreatePackage(*PackageName);
		if (FPackageName::DoesPackageExist(PackageName))
		{
			Package->FullyLoad();
		}
		UTexture2D* Texture = FindObject<UTexture2D>(Package, *Name);
		const bool bCreated = Texture == nullptr;
		if (bCreated)
		{
			Texture = NewObject<UTexture2D>(Package, *Name, RF_Public | RF_Standalone | RF_Transactional);
		}
		Texture->PreEditChange(nullptr);
		Texture->Source.Init(static_cast<int32>(Info.width), static_cast<int32>(Info.height), 1, 1, TSF_BGRA8, Bgra);
		// The same sampling as the runtime textures: colour ones sRGB, data ones (bump maps, masks,
		// normal maps) linear and uncompressed in sRGB terms.
		Texture->SRGB = Info.srgb;
		Texture->CompressionSettings = Info.srgb ? TC_Default : TC_Masks;
		Texture->CompressionNoAlpha = !Info.has_alpha && Info.srgb;
		Texture->LODGroup = Key.StartsWith(TEXT("textures/ui")) ? TEXTUREGROUP_UI : TEXTUREGROUP_World;
		Texture->MipGenSettings = TMGS_FromTextureGroup;
		Texture->AddressX = TA_Wrap;
		Texture->AddressY = TA_Wrap;
		Texture->PostEditChange();

		if (bCreated)
		{
			FAssetRegistryModule::AssetCreated(Texture);
		}
		Package->MarkPackageDirty();
		const FString FileName = FPackageName::LongPackageNameToFilename(PackageName, FPackageName::GetAssetPackageExtension());
		FSavePackageArgs Args;
		Args.TopLevelFlags = RF_Public | RF_Standalone;
		if (!UPackage::SavePackage(Package, Texture, *FileName, Args))
		{
			OutError = TEXT("couldn't save ") + FileName;
			return false;
		}
		return true;
	}

	static void Import(const TArray<FString>& Args)
	{
		if (GEditor && GEditor->PlayWorld)
		{
			UE_LOG(LogNoolith, Warning, TEXT("noolith.ImportTextures: stop Play first."));
			return;
		}
		FString Game = ConsoleString(TEXT("noolith.Game")).ToLower();
		bool bAll = false, bReimport = false;
		for (const FString& Arg : Args)
		{
			if (Arg == TEXT("all"))
			{
				bAll = true;
			}
			else if (Arg == TEXT("reimport"))
			{
				bReimport = true;
			}
			else
			{
				Game = Arg.ToLower();
			}
		}
		const FString DataDir = GameDataDir(Game);

		TArray<FString> Keys;
		if (bAll)
		{
			TArray<FString> Files;
			IFileManager::Get().FindFilesRecursive(Files, *FPaths::Combine(DataDir, TEXT("textures")), TEXT("*.ntex"), true, false);
			for (FString File : Files)
			{
				FPaths::MakePathRelativeTo(File, *(DataDir / TEXT("")));
				Keys.Add(FPaths::ChangeExtension(File, TEXT("")).Replace(TEXT("\\"), TEXT("/")).ToLower());
			}
		}
		else
		{
			FFileHelper::LoadFileToStringArray(Keys, *FPaths::Combine(DataDir, TEXT("textures_used.txt")));
		}
		if (Keys.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("noolith.ImportTextures: no textures listed for %s yet. Play a level first (it records the textures it uses), or use: noolith.ImportTextures %s all"), *Game, *Game);
			return;
		}

		TSharedRef<FCounts> Counts = MakeShared<FCounts>();
		TArray<FNoolithWorkItem> Work;
		for (const FString& RawKey : Keys)
		{
			const FString Key = RawKey.TrimStartAndEnd();
			if (Key.IsEmpty())
			{
				continue;
			}
			if (!bReimport && FPackageName::DoesPackageExist(NoolithImportedAssets::TexturePackage(Game, Key)))
			{
				++Counts->Skipped;
				continue;
			}
			Work.Add({TEXT("textures"), [Game, DataDir, Key, Counts]()
			{
				FString Error;
				if (ImportTexture(Game, DataDir, Key, Error))
				{
					++Counts->Imported;
				}
				else
				{
					++Counts->Failed;
					UE_LOG(LogNoolith, Verbose, TEXT("  %s: %s"), *Key, *Error);
				}
			}});
		}
		FNoolithProgress::RunOnGameThread(FString::Printf(TEXT("Importing %s textures"), *Game), MoveTemp(Work), [Counts]()
		{
			return FString::Printf(TEXT("%d textures imported, %d already imported, %d not imported (cube maps and volumes stay runtime textures). They stream from now on (noolith.ImportedTextures 0 to compare)."),
				Counts->Imported, Counts->Skipped, Counts->Failed);
		}, nullptr, 0.0);
	}
}

static FAutoConsoleCommand GNoolithImportTextures(
	TEXT("noolith.ImportTextures"),
	TEXT("Editor only: noolith.ImportTextures [game] [all] [reimport] - import the textures the game has used (or all) as streaming texture assets in /Game/Converted."),
	FConsoleCommandWithArgsDelegate::CreateStatic(&NoolithTextureImport::Import));

#endif // WITH_EDITOR
