#include "NoolithAssetSubsystem.h"
#include "Noolith.h"
#include "NoolithDebugHUD.h"
#include "NoolithTextureLoader.h"

#include "Engine/GameInstance.h"
#include "Engine/Texture.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "Misc/Paths.h"

static TAutoConsoleVariable<FString> CVarNoolithDataRoot(
	TEXT("noolith.DataRoot"),
	TEXT(""),
	TEXT("Folder holding converted game data. Empty = <Project>/ConvertedData."));

static TAutoConsoleVariable<FString> CVarNoolithGame(
	TEXT("noolith.Game"),
	TEXT("cop_original"),
	TEXT("Converted game to use: soc|cs|cop followed by _original or _ee."));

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

void UNoolithAssetSubsystem::ClearCache()
{
	TextureCache.Empty();
}

// ---- Console commands ---------------------------------------------------------------------------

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
		const FString Filter = Args.Num() > 0 ? Args[0].ToLower() : FString();

		int32 Loaded = 0, Failed = 0, Skipped = 0;
		const double Start = FPlatformTime::Seconds();
		for (const FString& File : Files)
		{
			FString Relative = File;
			FPaths::MakePathRelativeTo(Relative, *(Dir / TEXT("")));
			if (!Filter.IsEmpty() && !Relative.ToLower().Contains(Filter))
			{
				continue;
			}
			FString Error;
			if (Assets->TryLoadTexture(Relative, Error))
			{
				++Loaded;
			}
			else if (Error.Contains(TEXT("not supported yet")))
			{
				++Skipped;
			}
			else
			{
				++Failed;
				UE_LOG(LogNoolith, Warning, TEXT("  FAILED %s: %s"), *Relative, *Error);
			}
		}
		UE_LOG(LogNoolith, Display, TEXT("noolith.TestTextures: %d loaded, %d failed, %d skipped (cube/volume) in %.2f s from %s"),
			Loaded, Failed, Skipped, FPlatformTime::Seconds() - Start, *Dir);
		if (Files.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("No .ntex files found. Run NoolithConverter textures <game-folder> \"%s\" first."), *Dir);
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
