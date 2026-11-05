// Editor-only: one command that prepares everything for a test and presses Play.
//
// Editor console:
//   noolith.Test [game|all] [level|all] [nanite=0|1] [textures=0|1] [reconvert] [reimport] [noplay]
//   e.g. noolith.Test                          cop_original, zaton, with Nanite
//        noolith.Test cop_original zaton nanite=0
//        noolith.Test soc_original l01_escape
//        noolith.Test all all                  every game (one per game, originals first), every level
//   noolith.Levels                             converted games and levels, and which are imported
//
// Each step is skipped when its result already exists, so running it again just starts Play:
//   1. convert each game (noolith.Convert)             - if not converted yet, or with 'reconvert'
//   2. base materials (noolith.CreateBaseMaterials)    - if missing or out of date
//   3. Nanite import of each level (noolith.ImportNanite) - with nanite=1, if not imported (by this version), or 'reimport'
//   3b. texture import (noolith.ImportTextures)        - textures used in earlier Plays that aren't imported yet (textures=0 skips)
//   4. main menu map (noolith.CreateMenuLevel) and test map (noolith.CreateTestLevel) - if missing; then opens the test map
//   5. selects the game and level on the map's NoolithTestBootstrap and presses Play
// While playing, noolith.LoadLevel <game> <level> switches to another prepared level.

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
#include "Materials/MaterialExpressionScalarParameter.h"
#include "Misc/FileHelper.h"
#include "Misc/PackageName.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"
#include "PlayInEditorDataTypes.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

// NoolithTestLevelBuilder.cpp
namespace NoolithPackagingSetup
{
	bool IsSetUp();
}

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
		TFunction<TArray<FStep>()> Expand; // set instead of the above: replaced by the steps it returns
	};

	struct FRun
	{
		TArray<FString> Games;
		FString Level;           // a level name, or "all"
		bool bNanite = true;
		bool bReconvert = false;
		bool bReimport = false;
		bool bPlay = true;
		bool bTextures = true;
		TSet<FString> Converted; // converted during this run, so their Nanite imports are out of date

		FString PlayGame;        // what Play starts with
		FString PlayLevel;
		int32 Imports = 0;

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

	/** Converted by this converter version (older data is converted again: it lacks newer data). */
	static bool IsConverted(const FString& Game)
	{
		const ENoolithDataState State = NoolithGetDataState(GameDataDir(Game));
		if (State == ENoolithDataState::Outdated)
		{
			UE_LOG(LogNoolith, Display, TEXT("Noolith: %s was converted by an older converter; converting again (converter %s)."),
				*Game, *NoolithConverterVersion());
		}
		return State == ENoolithDataState::Current;
	}

	/** Textures recorded by earlier Plays (textures_used.txt) that haven't been imported as assets. */
	static int32 TexturesToImport(const FString& Game)
	{
		TArray<FString> Keys;
		FFileHelper::LoadFileToStringArray(Keys, *FPaths::Combine(GameDataDir(Game), TEXT("textures_used.txt")));
		int32 Count = 0;
		for (const FString& Key : Keys)
		{
			Count += !Key.TrimStartAndEnd().IsEmpty() && !FPackageName::DoesPackageExist(NoolithImportedAssets::TexturePackage(Game, Key.TrimStartAndEnd()));
		}
		return Count;
	}

	/** Converted levels of a game (folders with a level.json), sorted. */
	static TArray<FString> ConvertedLevels(const FString& Game)
	{
		TArray<FString> Dirs, Levels;
		const FString LevelsDir = FPaths::Combine(GameDataDir(Game), TEXT("levels"));
		IFileManager::Get().FindFiles(Dirs, *(LevelsDir / TEXT("*")), false, true);
		for (const FString& Dir : Dirs)
		{
			if (IFileManager::Get().FileExists(*FPaths::Combine(LevelsDir, Dir, TEXT("level.json"))))
			{
				Levels.Add(Dir.ToLower());
			}
		}
		Levels.Sort();
		return Levels;
	}

	/** "all": one install per game, the original if there is one, else the Enhanced Edition. */
	static TArray<FString> AllGames()
	{
		const TArray<FString> Installed = NoolithDetectGameNames();
		TArray<FString> Games;
		for (const TCHAR* Game : {TEXT("soc"), TEXT("cs"), TEXT("cop")})
		{
			const FString Original = FString(Game) + TEXT("_original"), Enhanced = FString(Game) + TEXT("_ee");
			if (Installed.Contains(Original))
			{
				Games.Add(Original);
			}
			else if (Installed.Contains(Enhanced))
			{
				Games.Add(Enhanced);
			}
		}
		return Games;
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
		if (!FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Materials/M_NoolithOpaque")) ||
			!FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Materials/M_NoolithSky")) ||
			!FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Materials/M_NoolithTerrain")) ||
			!FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Materials/M_NoolithGrass")) ||
			!FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Materials/M_NoolithWater")) ||
			!FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Materials/M_NoolithGlass")) ||
			!FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Materials/M_NoolithParticle")) ||
			!FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Materials/M_NoolithParticleAdd")))
		{
			return false;
		}
		// The sky material has the cloud layer (CloudsBlend).
		bool bSkyHasClouds = false;
		if (UMaterial* SkyMaterial = LoadObject<UMaterial>(nullptr, TEXT("/Game/Noolith/Materials/M_NoolithSky.M_NoolithSky")))
		{
			for (const UMaterialExpression* Expression : SkyMaterial->GetExpressions())
			{
				const UMaterialExpressionScalarParameter* Parameter = Cast<UMaterialExpressionScalarParameter>(Expression);
				bSkyHasClouds |= Parameter && Parameter->ParameterName == TEXT("CloudsBlend");
			}
		}
		if (!bSkyHasClouds)
		{
			return false;
		}
		// Up to date = allows Nanite and has the gloss parameters (RoughnessMatte, ...).
		UMaterial* Material = LoadObject<UMaterial>(nullptr, BaseMaterial);
		if (!Material || !Material->bUsedWithNanite)
		{
			return false;
		}
		for (const UMaterialExpression* Expression : Material->GetExpressions())
		{
			const UMaterialExpressionScalarParameter* Parameter = Cast<UMaterialExpressionScalarParameter>(Expression);
			if (Parameter && Parameter->ParameterName == TEXT("RoughnessMatte"))
			{
				return true;
			}
		}
		return false;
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
			It->Game = Run.PlayGame;
			It->Level = Run.PlayLevel;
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
		UE_LOG(LogNoolith, Display, TEXT("Noolith: Test - starting Play (%s, %s, Nanite %s). Switch level with noolith.LoadLevel <game> <level>; noolith.Levels lists them."),
			*Run.PlayGame, *Run.PlayLevel, Run.bNanite ? TEXT("on") : TEXT("off"));
	}

	static TSharedRef<FRun> MakeRun(const FRun& Settings)
	{
		TSharedRef<FRun> Run = MakeShared<FRun>(Settings);
		FRun* R = &Run.Get(); // the steps live inside the run, so a raw pointer is safe
		const auto Always = []() { return true; };

		for (const FString& Game : Run->Games)
		{
			Run->Steps.Add({TEXT("convert ") + Game,
				[R, Game]() { return R->bReconvert || !IsConverted(Game); },
				[R, Game]()
				{
					R->Converted.Add(Game);
					// Data from the previous converter (0.3) only lacks level data (collision materials,
					// copied level files): redo those steps rather than everything.
					const bool bUpdateOnly = !R->bReconvert && NoolithGetDataState(GameDataDir(Game)) == ENoolithDataState::Outdated;
					Exec(TEXT("noolith.Convert ") + Game + (bUpdateOnly ? TEXT(" steps=levels,copy") : TEXT("")));
				},
				[]() { return !NoolithIsConverting(); },
				[Game]()
				{
					const bool bOk = IsConverted(Game);
					if (!bOk)
					{
						UE_LOG(LogNoolith, Warning, TEXT("Noolith: Test - STOPPED: %s didn't convert (see above; noolith.DetectGames lists the names)."), *Game);
					}
					return bOk;
				}});
		}

		Run->Steps.Add({TEXT("base materials"),
			[]() { return !BaseMaterialsUpToDate(); },
			[]() { Exec(TEXT("noolith.CreateBaseMaterials")); },
			Always, Always});

		// The levels are only known once the games are converted: expand into one import per level.
		FStep Levels;
		Levels.Name = TEXT("levels");
		Levels.Expand = [R, Always]()
		{
			TArray<FStep> Imports;
			for (const FString& Game : R->Games)
			{
				const TArray<FString> Available = ConvertedLevels(Game);
				TArray<FString> Wanted;
				if (R->Level == TEXT("all"))
				{
					Wanted = Available;
				}
				else if (Available.Contains(R->Level))
				{
					Wanted.Add(R->Level);
				}
				else
				{
					UE_LOG(LogNoolith, Warning, TEXT("Noolith: Test - %s has no level %s (it has: %s)"), *Game, *R->Level, *FString::Join(Available, TEXT(", ")));
				}

				for (const FString& Level : Wanted)
				{
					if (R->PlayGame.IsEmpty())
					{
						R->PlayGame = Game;
						R->PlayLevel = Level;
					}
					// Prefer Call of Pripyat's Zaton, then each game's first level.
					if (Level == TEXT("zaton"))
					{
						R->PlayGame = Game;
						R->PlayLevel = Level;
					}
					if (!R->bNanite)
					{
						continue;
					}
					++R->Imports;
					Imports.Add({FString::Printf(TEXT("Nanite import %s %s"), *Game, *Level),
						[R, Game, Level]() { return R->Converted.Contains(Game) || R->bReimport || !IsImported(Game, Level); },
						[Game, Level]() { Exec(FString::Printf(TEXT("noolith.ImportNanite %s %s"), *Level, *Game)); },
						[]() { return !FNoolithProgress::IsAnyRunning(); },
						Always});
				}
			}
			if (R->Imports > 1)
			{
				UE_LOG(LogNoolith, Display, TEXT("Noolith: Test - %d levels to prepare; levels already imported are skipped."), R->Imports);
			}
			return Imports;
		};
		Run->Steps.Add(MoveTemp(Levels));

		// Textures the game has used so far, as streaming texture assets.
		for (const FString& Game : Run->Games)
		{
			Run->Steps.Add({TEXT("import textures ") + Game,
				[R, Game]() { return R->bTextures && TexturesToImport(Game) > 0; },
				[Game]() { Exec(TEXT("noolith.ImportTextures ") + Game); },
				[]() { return !FNoolithProgress::IsAnyRunning(); },
				Always});
		}

		Run->Steps.Add({TEXT("packaging settings"),
			[]() { return !NoolithPackagingSetup::IsSetUp(); },
			[]() { Exec(TEXT("noolith.SetupPackaging")); },
			Always, Always});

		Run->Steps.Add({TEXT("main menu map"),
			[]() { return !FPackageName::DoesPackageExist(TEXT("/Game/Noolith/Maps/L_NoolithMenu")); },
			[]() { Exec(TEXT("noolith.CreateMenuLevel")); },
			Always, Always});

		Run->Steps.Add({TEXT("test map"),
			[]() { return !FPackageName::DoesPackageExist(TestMap); },
			[]() { Exec(TEXT("noolith.CreateTestLevel")); },
			Always, Always});

		Run->Steps.Add({TEXT("play"),
			Always,
			[R]()
			{
				if (R->PlayGame.IsEmpty())
				{
					UE_LOG(LogNoolith, Warning, TEXT("Noolith: Test - STOPPED: no level to play."));
					return;
				}
				SetConsoleVariable(TEXT("noolith.Game"), R->PlayGame);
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
		FString Game = TEXT("cop_original");
		Settings.Level = TEXT("zaton");
		int32 Positional = 0;
		for (const FString& Arg : Args)
		{
			const FString A = Arg.ToLower();
			if (A == TEXT("nanite=0") || A == TEXT("nanite=1"))
			{
				Settings.bNanite = A.EndsWith(TEXT("1"));
			}
			else if (A == TEXT("textures=0") || A == TEXT("textures=1"))
			{
				Settings.bTextures = A.EndsWith(TEXT("1"));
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
				Game = A;
				++Positional;
			}
			else if (Positional == 1)
			{
				Settings.Level = A;
				++Positional;
			}
		}

		Settings.Games = Game == TEXT("all") ? AllGames() : TArray<FString>{Game};
		if (Settings.Games.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: Test - no S.T.A.L.K.E.R. games found (noolith.DetectGames)."));
			return;
		}
		UE_LOG(LogNoolith, Display, TEXT("Noolith: Test - STARTED (%s, %s, Nanite %s)"), *FString::Join(Settings.Games, TEXT(", ")), *Settings.Level,
			Settings.bNanite ? TEXT("on") : TEXT("off"));
		bGRunning = true;
		TSharedRef<FRun> Run = MakeRun(Settings);

		FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([Run](float) -> bool
		{
			while (Run->Current < Run->Steps.Num())
			{
				if (Run->Steps[Run->Current].Expand)
				{
					const TFunction<TArray<FStep>()> Expand = Run->Steps[Run->Current].Expand; // copy: the array changes below
					TArray<FStep> Expanded = Expand();
					Run->Steps.RemoveAt(Run->Current);
					Run->Steps.Insert(MoveTemp(Expanded), Run->Current);
					continue;
				}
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

static FAutoConsoleCommand GNoolithLevels(
	TEXT("noolith.Levels"),
	TEXT("List the converted games and their levels; * = imported with Nanite. Switch while playing with noolith.LoadLevel <game> <level>."),
	FConsoleCommandDelegate::CreateLambda([]()
	{
		TArray<FString> Games;
		IFileManager::Get().FindFiles(Games, *(FPaths::GetPath(NoolithTestRunner::GameDataDir(TEXT("x"))) / TEXT("*")), false, true);
		Games.Sort();
		for (const FString& Game : Games)
		{
			TArray<FString> Levels = NoolithTestRunner::ConvertedLevels(Game);
			for (FString& Level : Levels)
			{
				if (NoolithTestRunner::IsImported(Game, Level))
				{
					Level += TEXT("*");
				}
			}
			UE_LOG(LogNoolith, Display, TEXT("  %-14s %s"), *Game, *FString::Join(Levels, TEXT(", ")));
		}
		UE_LOG(LogNoolith, Display, TEXT("Noolith: %d converted games (* = imported with Nanite). Prepare more with noolith.Test <game|all> <level|all> noplay."), Games.Num());
	}));

static FAutoConsoleCommand GNoolithTest(
	TEXT("noolith.Test"),
	TEXT("Editor only: noolith.Test [game|all] [level|all] [nanite=0|1] [textures=0|1] [reconvert] [reimport] [noplay] - convert, import and set up whatever is missing, then Play. Default: cop_original zaton nanite=1."),
	FConsoleCommandWithArgsDelegate::CreateStatic(&NoolithTestRunner::Test));

#endif // WITH_EDITOR
