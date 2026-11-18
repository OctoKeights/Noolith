#include "NoolithLevelMenu.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithConversion.h"
#include "NoolithLevelActor.h"

#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/PlayerController.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "Kismet/GameplayStatics.h"
#include "Misc/PackageName.h"
#include "Misc/Paths.h"
#include "Styling/CoreStyle.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/Input/SComboBox.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

static TAutoConsoleVariable<int32> CVarNoolithLevelMenu(
	TEXT("noolith.LevelMenu"),
	1,
	TEXT("Show the level picker in the top-right corner while playing. Applies when Play starts."));

namespace
{
	const TCHAR* Separator = TEXT(" / ");
	const TCHAR* ConvertEntry = TEXT("(not converted - pick to convert)");

	FString CurrentGame()
	{
		static IConsoleVariable* const Var = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.Game"));
		return Var ? Var->GetString().ToLower() : FString();
	}
}

void FNoolithLevelMenu::Show(APlayerController* InOwner)
{
	Owner = InOwner;
	UGameViewportClient* GameViewport = InOwner && InOwner->GetWorld() ? InOwner->GetWorld()->GetGameViewport() : nullptr;
	if (Root.IsValid() || !GameViewport || CVarNoolithLevelMenu.GetValueOnGameThread() == 0)
	{
		return;
	}
	Viewport = GameViewport;
	Refresh();

	TWeakPtr<FNoolithLevelMenu> Weak = AsShared();
	const FSlateFontInfo Font = FCoreStyle::GetDefaultFontStyle("Regular", 11);
	SAssignNew(Root, SOverlay)
	.Visibility(EVisibility::SelfHitTestInvisible) // clicks outside the picker go to the game
	+ SOverlay::Slot()
	.HAlign(HAlign_Right)
	.VAlign(VAlign_Top)
	.Padding(FMargin(0.0f, 12.0f, 12.0f, 0.0f))
	[
		SNew(SBorder)
		.BorderImage(FCoreStyle::Get().GetBrush("ToolPanel.GroupBorder"))
		.BorderBackgroundColor(FLinearColor(0.0f, 0.0f, 0.0f, 0.6f))
		.Padding(FMargin(8.0f, 6.0f))
		[
			SNew(SVerticalBox)
			+ SVerticalBox::Slot()
			.AutoHeight()
			[
				SAssignNew(Combo, SComboBox<TSharedPtr<FString>>)
				.OptionsSource(&Options)
				.OnGenerateWidget_Lambda([Font](TSharedPtr<FString> Item)
				{
					return SNew(STextBlock).Font(Font).Text(FText::FromString(Item.IsValid() ? *Item : FString()));
				})
				.OnSelectionChanged_Lambda([Weak](TSharedPtr<FString> Item, ESelectInfo::Type Type)
				{
					TSharedPtr<FNoolithLevelMenu> Menu = Weak.Pin();
					if (Menu && Item.IsValid() && Type != ESelectInfo::Direct)
					{
						Menu->OnPicked(Item);
					}
				})
				.OnComboBoxOpening_Lambda([Weak]()
				{
					if (TSharedPtr<FNoolithLevelMenu> Menu = Weak.Pin())
					{
						Menu->Refresh(); // levels converted or imported since Play started
					}
				})
				[
					SNew(STextBlock)
					.Font(Font)
					.MinDesiredWidth(220.0f)
					.Text_Lambda([Weak]() { TSharedPtr<FNoolithLevelMenu> Menu = Weak.Pin(); return Menu ? Menu->CurrentLabel() : FText(); })
				]
			]
			+ SVerticalBox::Slot()
			.AutoHeight()
			.Padding(FMargin(0.0f, 4.0f, 0.0f, 0.0f))
			[
				SNew(SButton)
				.Text(FText::FromString(TEXT("Main menu")))
				.OnClicked_Lambda([Weak]()
				{
					if (TSharedPtr<FNoolithLevelMenu> Menu = Weak.Pin())
					{
						if (APlayerController* PC = Menu->Owner.Get())
						{
							OpenMainMenu(PC);
						}
					}
					return FReply::Handled();
				})
			]
			+ SVerticalBox::Slot()
			.AutoHeight()
			.Padding(FMargin(0.0f, 4.0f, 0.0f, 0.0f))
			[
				SNew(STextBlock)
				.Font(FCoreStyle::GetDefaultFontStyle("Regular", 8))
				.ColorAndOpacity(FLinearColor(0.7f, 0.7f, 0.7f))
				.Text(FText::FromString(GIsEditor ? TEXT("Shift+F1 frees the mouse to choose a level") : TEXT("Choose a level")))
			]
		]
	];
	GameViewport->AddViewportWidgetContent(Root.ToSharedRef(), 100);
}

void FNoolithLevelMenu::Hide()
{
	if (Root.IsValid() && Viewport.IsValid())
	{
		Viewport->RemoveViewportWidgetContent(Root.ToSharedRef());
	}
	Root.Reset();
	Combo.Reset();
}

const TCHAR* FNoolithLevelMenu::MenuMap = TEXT("/Game/Noolith/Maps/L_NoolithMenu");
const TCHAR* FNoolithLevelMenu::LevelMap = TEXT("/Game/Noolith/Maps/L_NoolithTest");

TArray<TPair<FString, FString>> FNoolithLevelMenu::ListLevels(const UObject* WorldContext, TArray<FString>* OutUnconverted)
{
	TArray<TPair<FString, FString>> Result;
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(WorldContext);
	if (!Assets)
	{
		return Result;
	}
	// Every game folder in the converted data root, every level with a level.json.
	const FString DataRoot = FPaths::GetPath(Assets->GetGameDataDir());
	TArray<FString> Games;
	IFileManager::Get().FindFiles(Games, *(DataRoot / TEXT("*")), false, true);
	Games.Sort();
	for (const FString& Game : Games)
	{
		TArray<FString> Levels;
		const FString LevelsDir = FPaths::Combine(DataRoot, Game, TEXT("levels"));
		IFileManager::Get().FindFiles(Levels, *(LevelsDir / TEXT("*")), false, true);
		Levels.Sort();
		for (const FString& Level : Levels)
		{
			if (IFileManager::Get().FileExists(*FPaths::Combine(LevelsDir, Level, TEXT("level.json"))))
			{
				Result.Emplace(Game.ToLower(), Level.ToLower());
			}
		}
	}
	if (OutUnconverted)
	{
		for (const FString& Installed : InstalledGames())
		{
			if (!Games.ContainsByPredicate([&Installed](const FString& G) { return G.Equals(Installed, ESearchCase::IgnoreCase); }))
			{
				OutUnconverted->Add(Installed);
			}
		}
	}
	return Result;
}

TArray<FString> FNoolithLevelMenu::InstalledGames(bool bRescan)
{
	// Game thread only (menus).
	static TArray<FString> Names;
	static bool bScanned = false;
	static bool bConversionSeen = false; // a conversion was running at an earlier call
	const bool bConverting = NoolithIsConverting();
	if (bRescan || !bScanned || (bConversionSeen && !bConverting))
	{
		Names = NoolithDetectGameNames();
		bScanned = true;
		bConversionSeen = false;
	}
	bConversionSeen |= bConverting;
	return Names;
}

void FNoolithLevelMenu::OpenMainMenu(const UObject* WorldContext)
{
	if (FPackageName::DoesPackageExist(MenuMap))
	{
		UGameplayStatics::OpenLevel(WorldContext, FName(MenuMap));
	}
	else
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: no main menu map yet (noolith.CreateMenuLevel in the editor)."));
	}
}

void FNoolithLevelMenu::OpenLevel(const UObject* WorldContext, const FString& Game, const FString& Level)
{
	if (!FPackageName::DoesPackageExist(LevelMap))
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: no level map yet (noolith.CreateTestLevel in the editor)."));
		return;
	}
	UGameplayStatics::OpenLevel(WorldContext, FName(LevelMap), true, FString::Printf(TEXT("NoolithGame=%s?NoolithLevel=%s"), *Game, *Level));
}

void FNoolithLevelMenu::OpenGame(const UObject* WorldContext, const FString& Game)
{
	if (!FPackageName::DoesPackageExist(LevelMap))
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: no level map yet (noolith.CreateTestLevel in the editor)."));
		return;
	}
	UGameplayStatics::OpenLevel(WorldContext, FName(LevelMap), true, FString::Printf(TEXT("NoolithGame=%s?NoolithMenu=1"), *Game));
}

void FNoolithLevelMenu::Refresh()
{
	if (!Owner.IsValid())
	{
		return;
	}
	TArray<FString> Unconverted;
	Options.Reset();
	for (const TPair<FString, FString>& Entry : ListLevels(Owner.Get(), &Unconverted))
	{
		Options.Add(MakeShared<FString>(Entry.Key + Separator + Entry.Value));
	}
	// Installed games that haven't been converted yet: picking one converts it.
	for (const FString& Game : Unconverted)
	{
		Options.Add(MakeShared<FString>(Game + Separator + ConvertEntry));
	}
	if (Combo.IsValid())
	{
		Combo->RefreshOptions();
	}
}

void FNoolithLevelMenu::OnPicked(TSharedPtr<FString> Item)
{
	FString Game, Level;
	APlayerController* PC = Owner.Get();
	if (!PC || !Item->Split(Separator, &Game, &Level))
	{
		return;
	}
	if (Level == ConvertEntry)
	{
		// Installed but not converted yet: convert in the background; its levels appear in the list
		// when it's done (they load without Nanite until imported with noolith.Test outside Play).
		GEngine->Exec(PC->GetWorld(), *(TEXT("noolith.Convert ") + Game));
		return;
	}
	GEngine->Exec(PC->GetWorld(), *FString::Printf(TEXT("noolith.LoadLevel %s %s"), *Game, *Level));
}

FText FNoolithLevelMenu::CurrentLabel() const
{
	FString Level;
	if (const APlayerController* PC = Owner.Get())
	{
		for (TActorIterator<ANoolithLevelActor> It(PC->GetWorld()); It; ++It)
		{
			Level = It->GetLevelName();
			if (It->IsBuilding())
			{
				Level += TEXT(" (loading...)");
			}
		}
	}
	return FText::FromString(Level.IsEmpty() ? TEXT("Choose a level") : CurrentGame() + Separator + Level);
}
