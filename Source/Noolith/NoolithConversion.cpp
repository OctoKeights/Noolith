// Runs the install-time converter inside Unreal (editor or game), with no external tool.
//
// Console (works in the editor's Output Log console, no Play needed):
//   noolith.DetectGames                        list S.T.A.L.K.E.R. installs found through GOG, Steam and Epic
//   noolith.Convert <name|folder|all> [glb] [enhance=0] [level=<name>] [steps=textures,models,animations,physics,levels,text,copy]
//                                              convert into <noolith.DataRoot>/<name>, e.g. noolith.Convert cop_original
//
// Conversion runs on a background thread; progress shows on screen and in the Output Log.

#include "Noolith.h"
#include "NoolithConversion.h"
#include "NoolithProgress.h"
#include "NoolithGpu.h"

#include "NoolithData/Conversion.h"
#include "NoolithData/GameInstall.h"
#include "NoolithData/Paths.h"
#include "NoolithData/VirtualFileSystem.h"

#include "Async/Async.h"
#include "Dom/JsonObject.h"
#include "Engine/Engine.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformProcess.h"
#include "HAL/PlatformTime.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

#include <algorithm>
#include <atomic>
#include <exception>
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

	FString InstallName(const noolith::GameInstall& Install)
	{
		return FString(ANSI_TO_TCHAR(noolith::ToShortString(Install.game))) +
			(Install.edition == noolith::Edition::Enhanced ? TEXT("_ee") : TEXT("_original"));
	}

	FString Describe(const noolith::GameInstall& Install)
	{
		FString Text = FString::Printf(TEXT("%s - %s"), ANSI_TO_TCHAR(noolith::ToString(Install.game)), ANSI_TO_TCHAR(noolith::ToString(Install.edition)));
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

	std::vector<noolith::GameInstall> Detect()
	{
		try
		{
			return noolith::FindInstalls();
		}
		catch (const std::exception& E)
		{
			Report(FString::Printf(TEXT("Noolith: looking for installs failed: %s"), *ToFString(E.what())), true);
			return {};
		}
	}

	void DetectGames()
	{
		const std::vector<noolith::GameInstall> Installs = Detect();
		if (Installs.empty())
		{
			Report(TEXT("Noolith: no S.T.A.L.K.E.R. installs found through GOG, Steam or Epic. Use noolith.Convert \"<game folder>\"."), true);
			return;
		}
		for (const noolith::GameInstall& Install : Installs)
		{
			UE_LOG(LogNoolith, Display, TEXT("  %-14s %s  %s"), *InstallName(Install), *Describe(Install), *ToFString(noolith::PathToUtf8(Install.root)));
		}
		Report(FString::Printf(TEXT("Noolith: found %d installs (see Output Log). Convert one with: noolith.Convert <name>"), static_cast<int32>(Installs.size())));
	}

	/** Converts one install. Runs on a worker thread. Returns true if every step succeeded. */
	bool ConvertOne(const noolith::GameInstall& Install, const FString& OutDir, const noolith::ConversionOptions& BaseOptions)
	{
		const FString Name = InstallName(Install);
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
					if (Step == TEXT("textures")) Options.steps |= noolith::StepTextures;
					else if (Step == TEXT("models")) Options.steps |= noolith::StepModels;
					else if (Step == TEXT("animations")) Options.steps |= noolith::StepAnimations;
					else if (Step == TEXT("physics")) Options.steps |= noolith::StepPhysics;
					else if (Step == TEXT("levels")) Options.steps |= noolith::StepLevels;
					else if (Step == TEXT("text")) Options.steps |= noolith::StepText;
					else if (Step == TEXT("copy")) Options.steps |= noolith::StepCopy;
					else UE_LOG(LogNoolith, Warning, TEXT("Unknown step '%s' ignored"), *Step);
				}
			}
			else
			{
				UE_LOG(LogNoolith, Warning, TEXT("Unknown option '%s' ignored"), *Arg);
			}
		}

		const FString Root = ConvertedDataRoot();
		Async(EAsyncExecution::Thread, [Target, Root, Options]()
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
				for (const noolith::GameInstall& Install : Detect())
				{
					const FString Name = InstallName(Install);
					if (Target.Equals(TEXT("all"), ESearchCase::IgnoreCase) || Target.Equals(Name, ESearchCase::IgnoreCase))
					{
						// One install per name (e.g. GOG and Steam copies of the same game)
						if (!Selected.empty() && std::any_of(Selected.begin(), Selected.end(),
							[&](const noolith::GameInstall& S) { return InstallName(S) == Name; }))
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
				ConvertOne(Install, FPaths::Combine(Root, InstallName(Install)), Options);
			}
			GIsConverting = false;
		});
	}
}

TArray<FString> NoolithDetectGameNames()
{
	TArray<FString> Names;
	for (const noolith::GameInstall& Install : NoolithConversion::Detect())
	{
		Names.AddUnique(NoolithConversion::InstallName(Install));
	}
	return Names;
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
	FString Text, Version;
	TSharedPtr<FJsonObject> Json;
	if (FFileHelper::LoadFileToString(Text, *FPaths::Combine(GameDataDir, TEXT("manifest.json"))) &&
		FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Text), Json) && Json.IsValid())
	{
		Json->TryGetStringField(TEXT("converter"), Version);
	}
	return Version;
}

ENoolithDataState NoolithGetDataState(const FString& GameDataDir)
{
	FString Text;
	if (!FFileHelper::LoadFileToString(Text, *FPaths::Combine(GameDataDir, TEXT("manifest.json"))))
	{
		return ENoolithDataState::Missing;
	}
	TSharedPtr<FJsonObject> Json;
	FString Version;
	if (FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Text), Json) && Json.IsValid())
	{
		Json->TryGetStringField(TEXT("converter"), Version);
	}
	return Version == NoolithConverterVersion() ? ENoolithDataState::Current : ENoolithDataState::Outdated;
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
