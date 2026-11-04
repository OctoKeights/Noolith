// Editor-only: one command that prepares everything for a test and presses Play.
//
// Editor console:
//   noolith.Test [game] [level] [nanite=0|1] [reconvert] [reimport] [noplay]
//   e.g. noolith.Test                      cop_original, zaton, with Nanite
//        noolith.Test cop_original zaton nanite=0
//
// Each step is skipped when its result already exists, so running it again just starts Play:
//   1. convert the game (noolith.Convert)             - if not converted yet, or with 'reconvert'
//   2. base materials (noolith.CreateBaseMaterials)   - if missing or older than the Nanite flag
//   3. Nanite import (noolith.ImportNanite <level>)   - with nanite=1, if not imported (by this version) yet, or with 'reimport'
//   4. test map (noolith.CreateTestLevel)             - if missing; then opens it
//   5. selects the game and level on the map's NoolithTestBootstrap and presses Play
//      (the bootstrap loads the level and places the test models)

#if WITH_EDITOR

#include "Noolith.h"
#include "NoolithConversion.h"
#include "NoolithImportedAssets.h"
#include "NoolithMeshInfo.h"
#include "NoolithProgress.h"
#include "NoolithTestBootstrap.h"

#include "Containers/Ticker.h"
#include "Dom/JsonObject.h"
#include "Editor.h"
#include "Engine/StaticMesh.h"
#include "EngineUtils.h"
#include "FileHelpers.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "IAssetViewport.h"
#include "LevelEditor.h"
#include "Materials/Material.h"
#include "Misc/FileHelper.h"
#include "Misc/PackageName.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"
#include "PlayInEditorDataTypes.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

namespace NoolithTestRunner
{
	static const TCHAR* TestMap = TEXT("/Game/Noolith/Maps/L_NoolithTest"); // made by noolith.CreateTestLevel
	static const TCHAR* BaseMaterial = TEXT("/Game/Noolith/Materials/M_NoolithOpaque.M_NoolithOpaque");

	struct FStep
	{
		FString Name;
		TFunction<bool()> IsNeeded;   // false = already done, skip
		TFunction<void()> Start;
		TFunction<bool()> IsFinished; // polled every frame after Start
		TFunction<bool()> Succeeded;  // checked once finished; false stops the run
	};

	struct FRun
	{
		FString Game;
		FString Level;
		bool bNanite = true;
		bool bReconvert = false;
		bool bReimport = false;
		bool bPlay = true;
		bool bConverted = false; // converted during this run, so the Nanite import is out of date

		TArray<FStep> Steps;
		int32 Current = 0;
		bool bStarted = false;
	};

	static bool bGRunning = false;

	static void Exec(const FString& Command)
	{
		UE_LOG(LogNoolith, Display, TEXT("Noolith: Test - running %s"), *Command);
		GEngine->Exec(nullptr, *Command);
	}

	static void SetConsoleVariable(const TCHAR* Name, const FString& Value)
	{
		if (IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(Name))
		{
			Var->Set(*Value, ECVF_SetByConsole);
		}
	}

	static FString GameDataDir(const FString& Game)
	{
		FString Root;
		if (IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.DataRoot")))
		{
			Root = Var->GetString();
		}
		if (Root.IsEmpty())
		{
			Root = FPaths::Combine(FPaths::ProjectDir(), TEXT("ConvertedData"));
		}
		return FPaths::ConvertRelativePathToFull(FPaths::Combine(Root, Game));
	}

	static bool IsConverted(const FString& Game)
	{
		return IFileManager::Get().FileExists(*FPaths::Combine(GameDataDir(Game), TEXT("manifest.json")));
	}

	/**
	 * The level was imported by the current importer: the first cell has its materials stored on
	 * the asset and the first collision cell exists (the import writes everything in one go).
	 */
	static bool IsImported(const FString& Game, const FString& Level)
	{
		FString JsonText;
		TSharedPtr<FJsonObject> Json;
		const FString File = FPaths::Combine(GameDataDir(Game), TEXT("levels"), Level, TEXT("level.json"));
		if (!FFileHelper::LoadFileToString(JsonText, *File) || !FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(JsonText), Json) || !Json.IsValid())
		{
			return false;
		}
		const TArray<TSharedPtr<FJsonValue>>& Cells = Json->GetArrayField(TEXT("cells"));
		if (Cells.Num() == 0)
		{
			return false;
		}
		const FString CellPackage = NoolithImportedAssets::LevelMeshPackage(Game, Level, Cells[0]->AsObject()->GetStringField(TEXT("mesh")));
		if (!FPackageName::DoesPackageExist(CellPackage))
		{
			return false;
		}
		UStaticMesh* Cell = LoadObject<UStaticMesh>(nullptr, *NoolithImportedAssets::ObjectPath(CellPackage));
		if (!Cell || !Cell->GetAssetUserData<UNoolithMeshInfo>())
		{
			return false;
		}
		const TArray<TSharedPtr<FJsonValue>>& Collision = Json->GetArrayField(TEXT("collision"));
		return Collision.Num() == 0 ||
			FPackageName::DoesPackageExist(NoolithImportedAssets::LevelMeshPackage(Game, Level, Collision[0]->AsString()));
	}

	static bool BaseMaterialsUpToDate()
	{
		if (!FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Materials/M_NoolithOpaque")))
		{
			return false;
		}
		const UMaterial* Material = LoadObject<UMaterial>(nullptr, BaseMaterial);
		return Material && Material->bUsedWithNanite;
	}

	static UWorld* EditorWorld()
	{
		return GEditor ? GEditor->GetEditorWorldContext().World() : nullptr;
	}

	static void OpenTestMap()
	{
		UWorld* World = EditorWorld();
		if (World && World->GetOutermost()->GetName() == TestMap)
		{
			return;
		}
		UE_LOG(LogNoolith, Display, TEXT("Noolith: Test - opening %s"), TestMap);
		FEditorFileUtils::SaveDirtyPackages(true, true, false); // asks before discarding unsaved changes
		UEditorLoadingAndSavingUtils::LoadMap(FPackageName::LongPackageNameToFilename(TestMap, FPackageName::GetMapPackageExtension()));
	}

	static void StartPlay(const FRun& Run)
	{
		// Tell the map's bootstrap what to load.
		int32 Bootstraps = 0;
		for (TActorIterator<ANoolithTestBootstrap> It(EditorWorld()); It; ++It)
		{
			It->Game = Run.Game;
			It->Level = Run.Level;
			++Bootstraps;
		}
		if (Bootstraps == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: Test - the open map has no NoolithTestBootstrap; delete %s and run noolith.Test again to recreate it."), TestMap);
		}
		if (!Run.bPlay)
		{
			UE_LOG(LogNoolith, Display, TEXT("Noolith: Test - ready. Press Play."));
			return;
		}

		FRequestPlaySessionParams Params;
		FLevelEditorModule& LevelEditor = FModuleManager::LoadModuleChecked<FLevelEditorModule>(TEXT("LevelEditor"));
		Params.DestinationSlateViewport = LevelEditor.GetFirstActiveViewport();
		GEditor->RequestPlaySession(Params);
		UE_LOG(LogNoolith, Display, TEXT("Noolith: Test - starting Play (%s, %s, Nanite %s)"), *Run.Game, *Run.Level, Run.bNanite ? TEXT("on") : TEXT("off"));
	}

	static TSharedRef<FRun> MakeRun(const FRun& Settings)
	{
		TSharedRef<FRun> Run = MakeShared<FRun>(Settings);
		FRun* R = &Run.Get(); // the steps live inside the run, so a raw pointer is safe
		const auto Always = []() { return true; };

		Run->Steps.Add({TEXT("convert"),
			[R]() { return R->bReconvert || !IsConverted(R->Game); },
			[R]() { R->bConverted = true; Exec(TEXT("noolith.Convert ") + R->Game); },
			[]() { return !NoolithIsConverting(); },
			[R]()
			{
				const bool bOk = IsConverted(R->Game);
				if (!bOk)
				{
					UE_LOG(LogNoolith, Warning, TEXT("Noolith: Test - STOPPED: %s didn't convert (see above; noolith.DetectGames lists the names)."), *R->Game);
				}
				return bOk;
			}});

		Run->Steps.Add({TEXT("base materials"),
			[]() { return !BaseMaterialsUpToDate(); },
			[]() { Exec(TEXT("noolith.CreateBaseMaterials")); },
			Always, Always});

		Run->Steps.Add({TEXT("Nanite import"),
			[R]() { return R->bNanite && (R->bConverted || R->bReimport || !IsImported(R->Game, R->Level)); },
			[R]() { Exec(FString::Printf(TEXT("noolith.ImportNanite %s %s"), *R->Level, *R->Game)); },
			[]() { return !FNoolithProgress::IsAnyRunning(); },
			Always});

		Run->Steps.Add({TEXT("test map"),
			[]() { return !FPackageName::DoesPackageExist(TestMap); },
			[]() { Exec(TEXT("noolith.CreateTestLevel")); },
			Always, Always});

		Run->Steps.Add({TEXT("play"),
			Always,
			[R]()
			{
				SetConsoleVariable(TEXT("noolith.Game"), R->Game);
				SetConsoleVariable(TEXT("noolith.LevelNanite"), R->bNanite ? TEXT("1") : TEXT("0"));
				OpenTestMap();
				StartPlay(*R);
			},
			Always, Always});
		return Run;
	}

	static void Test(const TArray<FString>& Args)
	{
		if (bGRunning)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: Test is already running."));
			return;
		}
		if (GEditor && GEditor->PlayWorld)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: Test - stop Play first."));
			return;
		}

		FRun Settings;
		Settings.Game = TEXT("cop_original");
		Settings.Level = TEXT("zaton");
		int32 Positional = 0;
		for (const FString& Arg : Args)
		{
			const FString A = Arg.ToLower();
			if (A == TEXT("nanite=0") || A == TEXT("nanite=1"))
			{
				Settings.bNanite = A.EndsWith(TEXT("1"));
			}
			else if (A == TEXT("reconvert"))
			{
				Settings.bReconvert = true;
			}
			else if (A == TEXT("reimport"))
			{
				Settings.bReimport = true;
			}
			else if (A == TEXT("noplay"))
			{
				Settings.bPlay = false;
			}
			else if (Positional == 0)
			{
				Settings.Game = A;
				++Positional;
			}
			else if (Positional == 1)
			{
				Settings.Level = A;
				++Positional;
			}
		}

		UE_LOG(LogNoolith, Display, TEXT("Noolith: Test - STARTED (%s, %s, Nanite %s)"), *Settings.Game, *Settings.Level, Settings.bNanite ? TEXT("on") : TEXT("off"));
		bGRunning = true;
		TSharedRef<FRun> Run = MakeRun(Settings);

		FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([Run](float) -> bool
		{
			while (Run->Current < Run->Steps.Num())
			{
				FStep& Step = Run->Steps[Run->Current];
				if (!Run->bStarted)
				{
					if (!Step.IsNeeded())
					{
						UE_LOG(LogNoolith, Display, TEXT("Noolith: Test - %s: already done"), *Step.Name);
						++Run->Current;
						continue;
					}
					Run->bStarted = true;
					Step.Start();
					return true; // let the step get going before polling it
				}
				if (!Step.IsFinished())
				{
					return true;
				}
				Run->bStarted = false;
				if (!Step.Succeeded())
				{
					bGRunning = false;
					return false;
				}
				++Run->Current;
			}
			bGRunning = false;
			return false;
		}));
	}
}

static FAutoConsoleCommand GNoolithTest(
	TEXT("noolith.Test"),
	TEXT("Editor only: noolith.Test [game] [level] [nanite=0|1] [reconvert] [reimport] [noplay] - convert, import and set up whatever is missing, then Play. Default: cop_original zaton nanite=1."),
	FConsoleCommandWithArgsDelegate::CreateStatic(&NoolithTestRunner::Test));

#endif // WITH_EDITOR
