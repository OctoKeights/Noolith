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

#include "NoolithText.h"

#include "noolith.h"

#include "Async/Async.h"
#include "Engine/Engine.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformProcess.h"
#include "HAL/PlatformTime.h"
#include "Misc/ConfigCacheIni.h"
#include "Misc/Paths.h"

#include <atomic>
#include <memory>

namespace NoolithConversion
{
	static std::atomic<bool> GIsConverting{false};
	static constexpr int32 MessageKey = 0x4E4F4F4C; // one on-screen line for status messages

	/** A game install, copied out of the core's NoolithGameInstall (which lives for its call). */
	struct FInstall
	{
		FString Root;
		FString Name; // its converted data's folder: "cop_original", "soc_ee", "anomaly"
		int32 Game = NOOLITH_GAME_SHADOW_OF_CHERNOBYL;
		FString GameName, EditionName, StoreName, Patch;
	};

	void AddInstall(void* User, const NoolithGameInstall* In)
	{
		FInstall& Out = static_cast<TArray<FInstall>*>(User)->AddDefaulted_GetRef();
		Out.Root = NoolithToString(In->root);
		Out.Name = NoolithToString(In->name);
		Out.Game = In->game;
		Out.GameName = NoolithToString(In->game_name);
		Out.EditionName = NoolithToString(In->edition_name);
		Out.StoreName = NoolithToString(In->store_name);
		Out.Patch = NoolithToString(In->patch);
	}

	/** The game in a folder; false if it isn't one Noolith knows. */
	bool IdentifyInstall(const FString& Folder, FInstall& Out)
	{
		TArray<FInstall> Found;
		const FNoolithUtf8 FolderText(Folder);
		if (!noolith_identify_install(FolderText.Str(), &AddInstall, &Found) || Found.Num() == 0)
		{
			return false;
		}
		Out = Found[0];
		return true;
	}

	FString GameName(const FInstall& Install)
	{
		return Install.Name; // "cop_original", "soc_ee", "anomaly"
	}

	FString Describe(const FInstall& Install)
	{
		FString Text = Install.Game == NOOLITH_GAME_ANOMALY ? FString(TEXT("Anomaly")) :
			FString::Printf(TEXT("%s - %s"), *Install.GameName, *Install.EditionName);
		if (!Install.Patch.IsEmpty())
		{
			Text += TEXT(" ") + Install.Patch;
		}
		return Text + FString::Printf(TEXT(" (%s)"), *Install.StoreName);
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
	TArray<FInstall> Detect(const TArray<FString>& Folders)
	{
		TArray<FInstall> Installs;
		noolith_find_installs(&AddInstall, &Installs);
		for (const FString& Folder : Folders)
		{
			// (an added folder that can't be read, moved or on a drive that's gone, just isn't listed)
			FInstall Install;
			if (IdentifyInstall(Folder, Install) &&
				!Installs.ContainsByPredicate([&Install](const FInstall& I) { return FPaths::IsSamePath(I.Root, Install.Root); }))
			{
				Installs.Add(Install);
			}
		}
		return Installs;
	}

	void DetectGames()
	{
		const TArray<FInstall> Installs = Detect(NoolithGameFolders());
		if (Installs.Num() == 0)
		{
			Report(TEXT("Noolith: no S.T.A.L.K.E.R. installs found through GOG, Steam or Epic. Add one with noolith.AddGame \"<game folder>\"."), true);
			return;
		}
		for (const FInstall& Install : Installs)
		{
			UE_LOG(LogNoolith, Display, TEXT("  %-14s %s  %s"), *GameName(Install), *Describe(Install), *Install.Root);
		}
		Report(FString::Printf(TEXT("Noolith: found %d installs (see Output Log). Convert one with: noolith.Convert <name>"), Installs.Num()));
	}

	/** The options the console gave (the C interface's are made from them for each conversion). */
	struct FOptions
	{
		uint32 Steps = NOOLITH_STEP_ALL;
		bool bWriteGlb = false;
		bool bEnhanceTextures = true;
		TArray<FString> Levels; // only these (none: every one)
	};

	/** The converter's progress, from its threads one at a time (FNoolithProgress is thread-safe and limits its log). */
	void ConversionProgress(void* User, NoolithStr Step, size_t Done, size_t Total)
	{
		FNoolithProgress::Update(*static_cast<const int32*>(User), NoolithToString(Step), static_cast<int64>(Done), static_cast<int64>(Total));
	}

	/** A texture upscaled and compressed on the graphics card, from the converter's threads; false: on the CPU. */
	bool ConversionGpuTexture(void*, const NoolithGpuTextureJob* Job, NoolithGpuTextureResult* Result)
	{
		FNoolithGpuTextureResult Done;
		if (!Job || !Result || !NoolithGpuEnhanceTexture(*Job, Done))
		{
			return false;
		}
		noolith_gpu_texture_result_set(Result, Done.Width, Done.Height, Done.Mips.GetData(), static_cast<size_t>(Done.Mips.Num()),
			NoolithStr{reinterpret_cast<const char*>(Done.Data.GetData()), static_cast<size_t>(Done.Data.Num())});
		return true;
	}

	void LogConversionStep(void*, const NoolithStepReport* Step)
	{
		UE_LOG(LogNoolith, Display, TEXT("  %-11s %6d converted, %4d failed, %8.1f MB"), *NoolithToString(Step->name),
			static_cast<int32>(Step->converted), static_cast<int32>(Step->failed), static_cast<double>(Step->bytes_out) / 1048576.0);
		for (size_t i = 0; i < Step->error_count && i < 20; ++i)
		{
			UE_LOG(LogNoolith, Warning, TEXT("    %s"), *NoolithToString(Step->errors[i]));
		}
		if (Step->error_count > 20)
		{
			UE_LOG(LogNoolith, Warning, TEXT("    ... and %d more"), static_cast<int32>(Step->error_count - 20));
		}
	}

	/** Converts one install. Runs on a worker thread. Returns true if every step succeeded. */
	bool ConvertOne(const FInstall& Install, const FString& OutDir, const FOptions& Base)
	{
		const FString Name = GameName(Install);
		Report(FString::Printf(TEXT("Noolith: converting %s from %s into %s"), *Describe(Install), *Install.Root, *OutDir));

		NoolithConversionOptions Options;
		noolith_conversion_options_init(&Options);
		Options.steps = Base.Steps;
		Options.write_glb = Base.bWriteGlb;
		Options.enhance_textures = Base.bEnhanceTextures;
		// The levels' names, held here while the conversion runs.
		TArray<TArray<ANSICHAR>> LevelBytes;
		for (const FString& Level : Base.Levels)
		{
			const FTCHARToUTF8 Utf8(*Level);
			LevelBytes.Emplace(Utf8.Get(), Utf8.Length());
		}
		TArray<NoolithStr> LevelNames;
		for (const TArray<ANSICHAR>& Bytes : LevelBytes)
		{
			LevelNames.Add(NoolithStr{Bytes.GetData(), static_cast<size_t>(Bytes.Num())});
		}
		Options.levels = LevelNames.GetData();
		Options.level_count = static_cast<size_t>(LevelNames.Num());

		const int32 Task = FNoolithProgress::Begin(TEXT("Converting ") + Name);
		NoolithConversionHost Host = {};
		Host.user = const_cast<int32*>(&Task);
		Host.progress = &ConversionProgress;
		// Texture upscaling and compression on the graphics card (falls back to the CPU per texture).
		Host.gpu_texture = NoolithGpuTexturesAvailable() ? &ConversionGpuTexture : nullptr;

		const FNoolithUtf8 RootText(Install.Root), OutText(OutDir);
		const std::unique_ptr<NoolithConversionReport, decltype(&noolith_conversion_report_free)> Result(
			noolith_convert(RootText.Str(), OutText.Str(), &Options, &Host), &noolith_conversion_report_free);
		if (!Result)
		{
			FNoolithProgress::End(Task, TEXT("failed: ") + NoolithToString(noolith_last_error()), false);
			return false;
		}
		const size_t Failed = noolith_conversion_report_each_step(Result.get(), &LogConversionStep, nullptr);
		// What the install's files couldn't give, and archived files whose CRC doesn't match (used
		// anyway, as the game does).
		TArray<FString> Warnings;
		noolith_conversion_report_each_warning(Result.get(), [](void* User, NoolithStr Text)
		{
			static_cast<TArray<FString>*>(User)->Add(NoolithToString(Text));
		}, &Warnings);
		for (int32 i = 0; i < Warnings.Num() && i < 20; ++i)
		{
			UE_LOG(LogNoolith, Warning, TEXT("  %s"), *Warnings[i]);
		}
		if (Warnings.Num() > 20)
		{
			UE_LOG(LogNoolith, Warning, TEXT("  ... and %d more warnings"), Warnings.Num() - 20);
		}
		FNoolithProgress::End(Task, FString::Printf(TEXT("done in %.0fs%s. Use it with: noolith.Game %s"), noolith_conversion_report_seconds(Result.get()),
			Failed ? *FString::Printf(TEXT(" (%d items failed, see Output Log)"), static_cast<int32>(Failed)) : TEXT(""), *Name),
			Failed == 0);
		return Failed == 0;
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

		NoolithConversionOptions Defaults;
		noolith_conversion_options_init(&Defaults);
		FOptions Options;
		Options.Steps = Defaults.steps;
		Options.bWriteGlb = Defaults.write_glb;
		Options.bEnhanceTextures = Defaults.enhance_textures;
		for (int32 i = FirstOption; i < Args.Num(); ++i)
		{
			const FString& Arg = Args[i];
			if (Arg.Equals(TEXT("glb"), ESearchCase::IgnoreCase))
			{
				Options.bWriteGlb = true;
			}
			else if (Arg.Equals(TEXT("enhance=0"), ESearchCase::IgnoreCase))
			{
				Options.bEnhanceTextures = false; // keep textures at their original size
			}
			else if (Arg.StartsWith(TEXT("level="), ESearchCase::IgnoreCase))
			{
				Options.Levels.Add(Arg.Mid(6));
			}
			else if (Arg.StartsWith(TEXT("steps="), ESearchCase::IgnoreCase))
			{
				Options.Steps = 0;
				TArray<FString> Steps;
				Arg.Mid(6).ParseIntoArray(Steps, TEXT(","), true);
				for (const FString& Step : Steps)
				{
					const FNoolithUtf8 StepText(Step.ToLower());
					if (const uint32 Bit = noolith_step_from_name(StepText.Str()))
					{
						Options.Steps |= Bit;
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
			TArray<FInstall> Selected;
			if (FPaths::DirectoryExists(Target))
			{
				FInstall Install;
				if (IdentifyInstall(Target, Install))
				{
					Selected.Add(Install);
				}
				else
				{
					Report(FString::Printf(TEXT("Noolith: %s is not a recognised S.T.A.L.K.E.R. install."), *Target), true);
				}
			}
			else
			{
				for (const FInstall& Install : Detect(Folders))
				{
					const FString Name = GameName(Install);
					if (Target.Equals(TEXT("all"), ESearchCase::IgnoreCase) || Target.Equals(Name, ESearchCase::IgnoreCase))
					{
						// One install per name (e.g. GOG and Steam copies of the same game)
						if (Selected.ContainsByPredicate([&Name](const FInstall& S) { return GameName(S) == Name; }))
						{
							continue;
						}
						Selected.Add(Install);
					}
				}
				if (Selected.Num() == 0)
				{
					Report(FString::Printf(TEXT("Noolith: no install called '%s'. Run noolith.DetectGames to see names, or pass a game folder."), *Target), true);
				}
			}

			for (const FInstall& Install : Selected)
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
	for (const NoolithConversion::FInstall& Install : NoolithConversion::Detect(NoolithGameFolders()))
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
	FInstall Install;
	if (!IdentifyInstall(Folder, Install))
	{
		OutError = FString::Printf(TEXT("%s isn't a S.T.A.L.K.E.R. game Noolith knows (Shadow of Chernobyl, Clear Sky, Call of Pripyat or Anomaly)"), *Folder);
		return false;
	}
	OutName = GameName(Install);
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
	return NoolithToString(noolith_converter_version());
}

namespace NoolithConversion
{
	/** Converted data's state, copied out of the core's NoolithDataStatus. */
	struct FDataStatus
	{
		int32 State = NOOLITH_DATA_MISSING;
		uint32 OutdatedSteps = 0;
		FString Converter; // the version that made it, when complete
		bool bSourceChanged = false;
	};

	/**
	 * manifest.json, read by the core: current only when every step ran completely at a version
	 * this build accepts (older manifests are read too) and, with bCheckSource, from the install as
	 * it is now (the install the manifest names, if it's still there).
	 */
	FDataStatus ReadGameDataStatus(const FString& GameDataDir, bool bCheckSource)
	{
		FDataStatus Out;
		const FNoolithUtf8 DirText(GameDataDir);
		noolith_data_status(DirText.Str(), bCheckSource, [](void* User, const NoolithDataStatus* Status)
		{
			FDataStatus& To = *static_cast<FDataStatus*>(User);
			To.State = Status->state;
			To.OutdatedSteps = Status->outdated_steps;
			To.Converter = NoolithToString(Status->converter);
			To.bSourceChanged = Status->source_changed;
		}, &Out);
		return Out;
	}
}

FString NoolithGetDataVersion(const FString& GameDataDir)
{
	return NoolithConversion::ReadGameDataStatus(GameDataDir, false).Converter;
}

ENoolithDataState NoolithGetDataState(const FString& GameDataDir, bool bCheckSource, bool* bOutSourceChanged)
{
	const NoolithConversion::FDataStatus Status = NoolithConversion::ReadGameDataStatus(GameDataDir, bCheckSource);
	if (bOutSourceChanged)
	{
		*bOutSourceChanged = Status.bSourceChanged;
	}
	switch (Status.State)
	{
	case NOOLITH_DATA_MISSING: return ENoolithDataState::Missing;
	case NOOLITH_DATA_CURRENT: return ENoolithDataState::Current;
	default: return ENoolithDataState::Outdated;
	}
}

FString NoolithGetOutdatedSteps(const FString& GameDataDir, bool bCheckSource)
{
	const uint32 Outdated = NoolithConversion::ReadGameDataStatus(GameDataDir, bCheckSource).OutdatedSteps;
	FString Steps;
	for (uint32 Bit = 1; Bit != 0 && Bit <= NOOLITH_STEP_REQUIRED; Bit <<= 1)
	{
		const NoolithStr Name = (Outdated & Bit) ? noolith_step_name(Bit) : NoolithStr{};
		if (Name.size > 0)
		{
			Steps += (Steps.IsEmpty() ? TEXT("") : TEXT(",")) + NoolithToString(Name);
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
