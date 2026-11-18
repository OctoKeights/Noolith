// Runs the install-time converter inside Unreal (editor or game), with no external tool.
//
// Console (works in the editor's Output Log console, no Play needed):
//   noolith.DetectGames                        list S.T.A.L.K.E.R. installs found through GOG, Steam and Epic,
//                                              and in the folders added with noolith.AddGame
//   noolith.AddGame <folder>                   add a game folder the stores don't know about (Anomaly)
//   noolith.RemoveGame <folder>                forget an added folder
//   noolith.Convert <name|folder|all> [glb] [enhance=0] [level=<name>] [steps=textures,models,animations,physics,levels,text,copy]
//                                              convert into <noolith.DataRoot>/<name>, e.g. noolith.Convert cop_original
//
// Conversion runs on a background thread; progress shows on screen and in the Output Log.

#include "NoolithConversion.h"
#include "NoolithLog.h"
#include "NoolithProgress.h"
#include "NoolithGpu.h"

#include "NoolithData/Conversion.h"
#include "NoolithData/GameInstall.h"
#include "NoolithData/Paths.h"
#include "NoolithData/VirtualFileSystem.h"

#include "Async/Async.h"
#include "Engine/Engine.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformProcess.h"
#include "HAL/PlatformTime.h"
#include "Misc/ConfigCacheIni.h"
#include "Misc/Paths.h"

#include <algorithm>
#include <atomic>
#include <cstdint>
#include <exception>
#include <optional>
#include <string>
#include <vector>

namespace NoolithConversion
{
	static std::atomic<bool> GIsConverting{false};
	static constexpr int32 MessageKey = 0x4E4F4F4C; // one on-screen line for status messages

	FString ToFString(const std::string& Utf8)
	{
		return FString(UTF8_TO_TCHAR(Utf8.c_str()));
	}

	std::string ToUtf8(const FString& Text)
	{
		return std::string(TCHAR_TO_UTF8(*Text));
	}

	FString GameName(const noolith::GameInstall& Install)
	{
		return ToFString(noolith::InstallName(Install)); // "cop_original", "soc_ee", "anomaly"
	}

	FString Describe(const noolith::GameInstall& Install)
	{
		FString Text = Install.game == noolith::Game::Anomaly ? FString(TEXT("Anomaly")) :
			FString::Printf(TEXT("%s - %s"), ANSI_TO_TCHAR(noolith::ToString(Install.game)), ANSI_TO_TCHAR(noolith::ToString(Install.edition)));
		if (!Install.patch.empty())
		{
			Text += TEXT(" ") + ToFString(Install.patch);
		}
		return Text + FString::Printf(TEXT(" (%s)"), ANSI_TO_TCHAR(noolith::ToString(Install.store)));
	}

	FString ConvertedDataRoot()
	{
		FString Root;
		if (IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.DataRoot")))
		{
			Root = Var->GetString();
		}
		if (Root.IsEmpty())
		{
			Root = NoolithDefaultDataRoot();
		}
		return FPaths::ConvertRelativePathToFull(Root);
	}

	/** Logs and shows a message on screen. Safe to call from any thread. */
	void Report(const FString& Message, bool bWarning = false, float Seconds = 8.0f)
	{
		if (bWarning)
		{
			UE_LOG(LogNoolith, Warning, TEXT("%s"), *Message);
		}
		else
		{
			UE_LOG(LogNoolith, Display, TEXT("%s"), *Message);
		}
		AsyncTask(ENamedThreads::GameThread, [Message, bWarning, Seconds]()
		{
			if (GEngine)
			{
				GEngine->AddOnScreenDebugMessage(MessageKey, Seconds, bWarning ? FColor::Orange : FColor::Cyan, Message);
			}
		});
	}

	static const TCHAR* FoldersSection = TEXT("Noolith.GameFolders");

	/** The stores' installs, then those in the added folders (Folders: from NoolithGameFolders, read on the game thread). */
	std::vector<noolith::GameInstall> Detect(const TArray<FString>& Folders)
	{
		std::vector<noolith::GameInstall> Installs;
		try
		{
			Installs = noolith::FindInstalls();
		}
		catch (const std::exception& E)
		{
			Report(FString::Printf(TEXT("Noolith: looking for installs failed: %s"), *ToFString(E.what())), true);
		}
		for (const FString& Folder : Folders)
		{
			try
			{
				if (auto Install = noolith::IdentifyInstall(noolith::PathFromUtf8(ToUtf8(Folder))))
				{
					const bool bKnown = std::any_of(Installs.begin(), Installs.end(), [&](const noolith::GameInstall& I)
					{
						return FPaths::IsSamePath(ToFString(noolith::PathToUtf8(I.root)), ToFString(noolith::PathToUtf8(Install->root)));
					});
					if (!bKnown)
					{
						Installs.push_back(*Install);
					}
				}
			}
			catch (const std::exception&)
			{
				// an added folder that can't be read (moved, drive gone) just isn't listed
			}
		}
		return Installs;
	}

	void DetectGames()
	{
		const std::vector<noolith::GameInstall> Installs = Detect(NoolithGameFolders());
		if (Installs.empty())
		{
			Report(TEXT("Noolith: no S.T.A.L.K.E.R. installs found through GOG, Steam or Epic. Add one with noolith.AddGame \"<game folder>\"."), true);
			return;
		}
		for (const noolith::GameInstall& Install : Installs)
		{
			UE_LOG(LogNoolith, Display, TEXT("  %-14s %s  %s"), *GameName(Install), *Describe(Install), *ToFString(noolith::PathToUtf8(Install.root)));
		}
		Report(FString::Printf(TEXT("Noolith: found %d installs (see Output Log). Convert one with: noolith.Convert <name>"), static_cast<int32>(Installs.size())));
	}

	/** Converts one install. Runs on a worker thread. Returns true if every step succeeded. */
	bool ConvertOne(const noolith::GameInstall& Install, const FString& OutDir, const noolith::ConversionOptions& BaseOptions)
	{
		const FString Name = GameName(Install);
		Report(FString::Printf(TEXT("Noolith: converting %s from %s into %s"), *Describe(Install), *ToFString(noolith::PathToUtf8(Install.root)), *OutDir));

		noolith::ConversionOptions Options = BaseOptions;
		const int32 Task = FNoolithProgress::Begin(TEXT("Converting ") + Name);
		// Texture upscaling and compression on the graphics card (falls back to the CPU per texture).
		if (NoolithGpuTexturesAvailable())
		{
			Options.gpuTextures = [](const noolith::GpuTextureJob& Job, noolith::GpuTextureResult& Result)
			{
				return NoolithGpuEnhanceTexture(Job, Result);
			};
		}
		Options.progress = [Task](const std::string& Step, std::size_t Done, std::size_t Total)
		{
			// Called from worker threads, serialised by the library. FNoolithProgress is thread-safe
			// and limits how often it logs.
			FNoolithProgress::Update(Task, ToFString(Step), static_cast<int64>(Done), static_cast<int64>(Total));
		};

		try
		{
			const noolith::VirtualFileSystem Vfs(Install);
			for (const std::string& Warning : Vfs.Warnings())
			{
				UE_LOG(LogNoolith, Warning, TEXT("  %s"), *ToFString(Warning));
			}
			const noolith::ConversionReport Result = noolith::ConvertInstall(Vfs, noolith::PathFromUtf8(ToUtf8(OutDir)), Options);

			std::size_t Failed = 0;
			for (const auto& [StepName, Step] : Result.steps)
			{
				UE_LOG(LogNoolith, Display, TEXT("  %-11s %6d converted, %4d failed, %8.1f MB"), *ToFString(StepName),
					static_cast<int32>(Step.converted), static_cast<int32>(Step.failed), Step.bytesOut / 1048576.0);
				for (std::size_t i = 0; i < Step.errors.size() && i < 20; ++i)
				{
					UE_LOG(LogNoolith, Warning, TEXT("    %s"), *ToFString(Step.errors[i]));
				}
				if (Step.errors.size() > 20)
				{
					UE_LOG(LogNoolith, Warning, TEXT("    ... and %d more"), static_cast<int32>(Step.errors.size() - 20));
				}
				Failed += Step.failed;
			}
			if (!Result.warnings.empty())
			{
				// Archive files whose CRC doesn't match: used anyway, as the game does.
				UE_LOG(LogNoolith, Warning, TEXT("  %d archived files have a wrong CRC (used anyway), e.g. %s"),
					static_cast<int32>(Result.warnings.size()), *ToFString(Result.warnings.front()));
			}
			FNoolithProgress::End(Task, FString::Printf(TEXT("done in %.0fs%s. Use it with: noolith.Game %s"), Result.seconds,
				Failed ? *FString::Printf(TEXT(" (%d items failed, see Output Log)"), static_cast<int32>(Failed)) : TEXT(""), *Name),
				Failed == 0);
			return Failed == 0;
		}
		catch (const std::exception& E)
		{
			FNoolithProgress::End(Task, TEXT("failed: ") + ToFString(E.what()), false);
			return false;
		}
		catch (...)
		{
			FNoolithProgress::End(Task, TEXT("failed"), false);
			return false;
		}
	}

	void Convert(const TArray<FString>& Args)
	{
		if (Args.Num() == 0)
		{
			Report(TEXT("Usage: noolith.Convert <name|folder|all> [glb] [level=<name>] [steps=textures,models,animations,physics,levels,text,copy]. "
				"Run noolith.DetectGames to see names."), true);
			return;
		}
		if (GIsConverting.exchange(true))
		{
			Report(TEXT("Noolith: a conversion is already running."), true);
			return;
		}

		// Console arguments are split on spaces, so a folder like "C:\Program Files (x86)\..." arrives in
		// pieces: take the longest run of leading arguments that forms an existing folder.
		FString Target = Args[0].TrimQuotes();
		int32 FirstOption = 1;
		for (int32 Count = Args.Num(); Count >= 1; --Count)
		{
			FString Joined;
			for (int32 i = 0; i < Count; ++i)
			{
				Joined += (i ? TEXT(" ") : TEXT("")) + Args[i];
			}
			Joined = Joined.TrimQuotes();
			if (FPaths::DirectoryExists(Joined))
			{
				Target = Joined;
				FirstOption = Count;
				break;
			}
		}

		noolith::ConversionOptions Options;
		for (int32 i = FirstOption; i < Args.Num(); ++i)
		{
			const FString& Arg = Args[i];
			if (Arg.Equals(TEXT("glb"), ESearchCase::IgnoreCase))
			{
				Options.writeGlb = true;
			}
			else if (Arg.Equals(TEXT("enhance=0"), ESearchCase::IgnoreCase))
			{
				Options.enhanceTextures = false; // keep textures at their original size
			}
			else if (Arg.StartsWith(TEXT("level="), ESearchCase::IgnoreCase))
			{
				Options.levels.push_back(ToUtf8(Arg.Mid(6)));
			}
			else if (Arg.StartsWith(TEXT("steps="), ESearchCase::IgnoreCase))
			{
				Options.steps = 0;
				TArray<FString> Steps;
				Arg.Mid(6).ParseIntoArray(Steps, TEXT(","), true);
				for (const FString& Step : Steps)
				{
					if (const std::uint32_t Bit = noolith::StepFromName(ToUtf8(Step.ToLower())))
					{
						Options.steps |= Bit;
					}
					else
					{
						UE_LOG(LogNoolith, Warning, TEXT("Unknown step '%s' ignored"), *Step);
					}
				}
			}
			else
			{
				UE_LOG(LogNoolith, Warning, TEXT("Unknown option '%s' ignored"), *Arg);
			}
		}

		const FString Root = ConvertedDataRoot();
		const TArray<FString> Folders = NoolithGameFolders();
		Async(EAsyncExecution::Thread, [Target, Root, Options, Folders]()
		{
			std::vector<noolith::GameInstall> Selected;
			if (FPaths::DirectoryExists(Target))
			{
				if (auto Install = noolith::IdentifyInstall(noolith::PathFromUtf8(ToUtf8(Target))))
				{
					Selected.push_back(*Install);
				}
				else
				{
					Report(FString::Printf(TEXT("Noolith: %s is not a recognised S.T.A.L.K.E.R. install."), *Target), true);
				}
			}
			else
			{
				for (const noolith::GameInstall& Install : Detect(Folders))
				{
					const FString Name = GameName(Install);
					if (Target.Equals(TEXT("all"), ESearchCase::IgnoreCase) || Target.Equals(Name, ESearchCase::IgnoreCase))
					{
						// One install per name (e.g. GOG and Steam copies of the same game)
						if (!Selected.empty() && std::any_of(Selected.begin(), Selected.end(),
							[&](const noolith::GameInstall& S) { return GameName(S) == Name; }))
						{
							continue;
						}
						Selected.push_back(Install);
					}
				}
				if (Selected.empty())
				{
					Report(FString::Printf(TEXT("Noolith: no install called '%s'. Run noolith.DetectGames to see names, or pass a game folder."), *Target), true);
				}
			}

			for (const noolith::GameInstall& Install : Selected)
			{
				ConvertOne(Install, FPaths::Combine(Root, GameName(Install)), Options);
			}
			GIsConverting = false;
		});
	}
}

TArray<FString> NoolithDetectGameNames()
{
	TArray<FString> Names;
	for (const noolith::GameInstall& Install : NoolithConversion::Detect(NoolithGameFolders()))
	{
		Names.AddUnique(NoolithConversion::GameName(Install));
	}
	return Names;
}

TArray<FString> NoolithGameFolders()
{
	TArray<FString> Folders;
	if (GConfig)
	{
		GConfig->GetArray(NoolithConversion::FoldersSection, TEXT("Folder"), Folders, GGameUserSettingsIni);
	}
	return Folders;
}

bool NoolithAddGameFolder(const FString& FolderIn, FString& OutName, FString& OutError)
{
	using namespace NoolithConversion;
	const FString Folder = FPaths::ConvertRelativePathToFull(FolderIn.TrimStartAndEnd().TrimQuotes());
	if (Folder.IsEmpty() || !FPaths::DirectoryExists(Folder))
	{
		OutError = FString::Printf(TEXT("there is no folder %s"), *Folder);
		return false;
	}
	std::optional<noolith::GameInstall> Install;
	try
	{
		Install = noolith::IdentifyInstall(noolith::PathFromUtf8(ToUtf8(Folder)));
	}
	catch (const std::exception& E)
	{
		OutError = ToFString(E.what());
		return false;
	}
	if (!Install)
	{
		OutError = FString::Printf(TEXT("%s isn't a S.T.A.L.K.E.R. game Noolith knows (Shadow of Chernobyl, Clear Sky, Call of Pripyat or Anomaly)"), *Folder);
		return false;
	}
	OutName = GameName(*Install);
	TArray<FString> Folders = NoolithGameFolders();
	if (GConfig && !Folders.ContainsByPredicate([&Folder](const FString& F) { return FPaths::IsSamePath(F, Folder); }))
	{
		Folders.Add(Folder);
		GConfig->SetArray(FoldersSection, TEXT("Folder"), Folders, GGameUserSettingsIni);
		GConfig->Flush(false, GGameUserSettingsIni);
	}
	return true;
}

void NoolithRemoveGameFolder(const FString& FolderIn)
{
	using namespace NoolithConversion;
	const FString Folder = FPaths::ConvertRelativePathToFull(FolderIn.TrimStartAndEnd().TrimQuotes());
	TArray<FString> Folders = NoolithGameFolders();
	if (Folders.RemoveAll([&Folder](const FString& F) { return FPaths::IsSamePath(F, Folder); }) > 0 && GConfig)
	{
		GConfig->SetArray(FoldersSection, TEXT("Folder"), Folders, GGameUserSettingsIni);
		GConfig->Flush(false, GGameUserSettingsIni);
	}
}

FString NoolithDefaultDataRoot()
{
	const FString Local = FPaths::ConvertRelativePathToFull(FPaths::Combine(FPaths::ProjectDir(), TEXT("ConvertedData")));
#if WITH_EDITOR
	return Local;
#else
	if (IFileManager::Get().DirectoryExists(*Local))
	{
		return Local;
	}
	return FPaths::Combine(FPlatformProcess::UserSettingsDir(), TEXT("Noolith"), TEXT("ConvertedData"));
#endif
}

FString NoolithConverterVersion()
{
	return FString(UTF8_TO_TCHAR(noolith::kConverterVersion));
}

FString NoolithGetDataVersion(const FString& GameDataDir)
{
	return NoolithConversion::ToFString(noolith::ReadDataStatus(noolith::PathFromUtf8(NoolithConversion::ToUtf8(GameDataDir))).converter);
}

namespace NoolithConversion
{
	/**
	 * manifest.json, read by the converter library: current only when every step ran completely at a
	 * version this build accepts (older manifests are read too) and, with bCheckSource, from the
	 * install as it is now (the install the manifest names, if it's still there).
	 */
	noolith::DataStatus ReadGameDataStatus(const FString& GameDataDir, bool bCheckSource)
	{
		const std::filesystem::path Dir = noolith::PathFromUtf8(ToUtf8(GameDataDir));
		std::string Fingerprint;
		if (bCheckSource)
		{
			if (const std::optional<noolith::GameInstall> Install = noolith::ConvertedFrom(Dir))
			{
				Fingerprint = noolith::VirtualFileSystem::SourceFingerprint(*Install);
			}
		}
		return noolith::ReadDataStatus(Dir, Fingerprint);
	}
}

ENoolithDataState NoolithGetDataState(const FString& GameDataDir, bool bCheckSource, bool* bOutSourceChanged)
{
	const noolith::DataStatus Status = NoolithConversion::ReadGameDataStatus(GameDataDir, bCheckSource);
	if (bOutSourceChanged)
	{
		*bOutSourceChanged = Status.sourceChanged;
	}
	switch (Status.state)
	{
	case noolith::DataState::Missing: return ENoolithDataState::Missing;
	case noolith::DataState::Current: return ENoolithDataState::Current;
	default: return ENoolithDataState::Outdated;
	}
}

FString NoolithGetOutdatedSteps(const FString& GameDataDir, bool bCheckSource)
{
	const std::uint32_t Outdated = NoolithConversion::ReadGameDataStatus(GameDataDir, bCheckSource).outdatedSteps;
	FString Steps;
	for (std::uint32_t Bit = 1; Bit != 0 && Bit <= noolith::StepRequired; Bit <<= 1)
	{
		if ((Outdated & Bit) && noolith::StepName(Bit))
		{
			Steps += (Steps.IsEmpty() ? TEXT("") : TEXT(",")) + FString(ANSI_TO_TCHAR(noolith::StepName(Bit)));
		}
	}
	return Steps;
}

bool NoolithIsConverting()
{
	return NoolithConversion::GIsConverting.load();
}

static FAutoConsoleCommand GNoolithDetectGames(
	TEXT("noolith.DetectGames"),
	TEXT("List S.T.A.L.K.E.R. installs found through GOG, Steam and Epic, with the names noolith.Convert uses."),
	FConsoleCommandDelegate::CreateStatic(&NoolithConversion::DetectGames));

static FAutoConsoleCommand GNoolithConvert(
	TEXT("noolith.Convert"),
	TEXT("noolith.Convert <name|folder|all> [glb] [enhance=0] [level=<name>] [steps=...] - convert a game install into ConvertedData/<name> in the background."),
	FConsoleCommandWithArgsDelegate::CreateStatic(&NoolithConversion::Convert));

static FAutoConsoleCommand GNoolithAddGame(
	TEXT("noolith.AddGame"),
	TEXT("noolith.AddGame <folder> - add a game folder the stores don't know about (e.g. noolith.AddGame C:\\- Anomaly); then noolith.Convert <name>."),
	FConsoleCommandWithArgsDelegate::CreateLambda([](const TArray<FString>& Args)
	{
		// Console arguments are split on spaces: the folder is all of them.
		const FString Folder = FString::Join(Args, TEXT(" "));
		FString Name, Error;
		if (NoolithAddGameFolder(Folder, Name, Error))
		{
			NoolithConversion::Report(FString::Printf(TEXT("Noolith: added %s as %s. Convert it with: noolith.Convert %s"), *Folder, *Name, *Name));
		}
		else
		{
			NoolithConversion::Report(TEXT("Noolith: ") + Error, true);
		}
	}));

static FAutoConsoleCommand GNoolithRemoveGame(
	TEXT("noolith.RemoveGame"),
	TEXT("noolith.RemoveGame <folder> - forget a game folder added with noolith.AddGame (its converted data stays)."),
	FConsoleCommandWithArgsDelegate::CreateLambda([](const TArray<FString>& Args)
	{
		NoolithRemoveGameFolder(FString::Join(Args, TEXT(" ")));
	}));
