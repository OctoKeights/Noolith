#include "NoolithMenuGameMode.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithConversion.h"
#include "NoolithLevelMenu.h"
#include "NoolithSettings.h"

#include "Containers/Ticker.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "GameFramework/SpectatorPawn.h"
#include "HAL/FileManager.h"
#include "Kismet/KismetSystemLibrary.h"
#include "Misc/Paths.h"
#include "Styling/CoreStyle.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/Input/SCheckBox.h"
#include "Widgets/Input/SEditableTextBox.h"
#include "Widgets/Input/SSlider.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Layout/SScrollBox.h"
#include "Widgets/Layout/SWidgetSwitcher.h"
#include "Widgets/Layout/SWrapBox.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/SCompoundWidget.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

ANoolithMenuGameMode::ANoolithMenuGameMode()
{
	HUDClass = ANoolithMenuHUD::StaticClass();
	DefaultPawnClass = ASpectatorPawn::StaticClass();
}

void ANoolithMenuGameMode::InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage)
{
	Super::InitGame(MapName, Options, ErrorMessage);
	FNoolithSettings::Load();
}

namespace
{
	FSlateFontInfo MenuFont(int32 Size, const char* Style = "Regular")
	{
		return FCoreStyle::GetDefaultFontStyle(Style, Size);
	}

	const FLinearColor MenuAccent(0.85f, 0.65f, 0.25f);
	const FLinearColor MenuDim(0.65f, 0.65f, 0.65f);

	class SNoolithMainMenu : public SCompoundWidget
	{
	public:
		SLATE_BEGIN_ARGS(SNoolithMainMenu) {}
			SLATE_ARGUMENT(TWeakObjectPtr<APlayerController>, Owner)
		SLATE_END_ARGS()

		void Construct(const FArguments& InArgs)
		{
			Owner = InArgs._Owner;
			ChildSlot
			[
				SNew(SBorder)
				.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
				.BorderBackgroundColor(FLinearColor(0.02f, 0.025f, 0.02f, 1.0f))
				.Padding(FMargin(60.0f, 50.0f))
				[
					SNew(SHorizontalBox)
					// Title and page buttons
					+ SHorizontalBox::Slot()
					.AutoWidth()
					.Padding(FMargin(0.0f, 0.0f, 60.0f, 0.0f))
					[
						SNew(SVerticalBox)
						+ SVerticalBox::Slot().AutoHeight()
						[
							SNew(STextBlock).Font(MenuFont(48, "Bold")).ColorAndOpacity(MenuAccent).Text(FText::FromString(TEXT("NOOLITH")))
						]
						+ SVerticalBox::Slot().AutoHeight().Padding(FMargin(0.0f, 0.0f, 0.0f, 40.0f))
						[
							SNew(STextBlock).Font(MenuFont(11)).ColorAndOpacity(MenuDim)
							.Text(FText::FromString(TEXT("S.T.A.L.K.E.R. on Unreal Engine - a non-commercial fan project")))
						]
						+ SVerticalBox::Slot().AutoHeight()[PageButton(TEXT("Play"), 0)]
						+ SVerticalBox::Slot().AutoHeight()[PageButton(TEXT("Install games"), 1)]
						+ SVerticalBox::Slot().AutoHeight()[PageButton(TEXT("Settings"), 2)]
						+ SVerticalBox::Slot().AutoHeight().Padding(FMargin(0.0f, 30.0f, 0.0f, 0.0f))
						[
							MenuButton(TEXT("Quit"), FOnClicked::CreateLambda([this]() { return OnQuit(); }))
						]
					]
					// Page
					+ SHorizontalBox::Slot()
					.FillWidth(1.0f)
					[
						SAssignNew(Pages, SWidgetSwitcher)
						+ SWidgetSwitcher::Slot()[SAssignNew(PlayPage, SScrollBox)]
						+ SWidgetSwitcher::Slot()[SAssignNew(InstallPage, SScrollBox)]
						+ SWidgetSwitcher::Slot()[MakeSettingsPage()]
					]
				]
			];
			RebuildPlayPage();
			RebuildInstallPage();
		}

	private:
		TSharedRef<SWidget> MenuButton(const TCHAR* Label, FOnClicked OnClicked)
		{
			return SNew(SBox)
				.WidthOverride(260.0f)
				.Padding(FMargin(0.0f, 4.0f))
				[
					SNew(SButton)
					.OnClicked(OnClicked)
					.ContentPadding(FMargin(14.0f, 8.0f))
					[
						SNew(STextBlock).Font(MenuFont(16)).Text(FText::FromString(Label))
					]
				];
		}

		TSharedRef<SWidget> PageButton(const TCHAR* Label, int32 Page)
		{
			return MenuButton(Label, FOnClicked::CreateLambda([this, Page]()
			{
				if (Page == 0)
				{
					RebuildPlayPage();
				}
				else if (Page == 1)
				{
					RebuildInstallPage(true); // games installed since the last look
				}
				Pages->SetActiveWidgetIndex(Page);
				return FReply::Handled();
			}));
		}

		TSharedRef<SWidget> Heading(const FString& Text)
		{
			return SNew(STextBlock).Font(MenuFont(20, "Bold")).ColorAndOpacity(MenuAccent).Text(FText::FromString(Text));
		}

		void RebuildPlayPage()
		{
			PlayPage->ClearChildren();
			PlayPage->AddSlot().Padding(FMargin(0.0f, 0.0f, 0.0f, 12.0f))[Heading(TEXT("Play"))];
			TArray<FString> Unconverted;
			const TArray<TPair<FString, FString>> Levels = FNoolithLevelMenu::ListLevels(Owner.Get(), &Unconverted);
			if (Levels.Num() == 0)
			{
				PlayPage->AddSlot()[SNew(STextBlock).Font(MenuFont(12)).ColorAndOpacity(MenuDim)
					.Text(FText::FromString(TEXT("No converted games yet. Convert one under Install games.")))];
			}
			FString CurrentGame;
			TSharedPtr<SWrapBox> Row;
			for (const TPair<FString, FString>& Entry : Levels)
			{
				if (Entry.Key != CurrentGame)
				{
					CurrentGame = Entry.Key;
					const FString GameName = CurrentGame;
					PlayPage->AddSlot().Padding(FMargin(0.0f, 14.0f, 0.0f, 4.0f))
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(FMargin(0.0f, 0.0f, 12.0f, 0.0f))
						[
							SNew(STextBlock).Font(MenuFont(14, "Bold")).Text(FText::FromString(CurrentGame))
						]
						+ SHorizontalBox::Slot().AutoWidth()
						[
							// The game's own main menu (its scripts and UI): New game, Options, ...
							SNew(SButton)
							.ContentPadding(FMargin(10.0f, 4.0f))
							.OnClicked_Lambda([this, GameName]()
							{
								FNoolithSettings::Save();
								FNoolithLevelMenu::OpenGame(Owner.Get(), GameName);
								return FReply::Handled();
							})
							[
								SNew(STextBlock).Font(MenuFont(12)).ColorAndOpacity(MenuAccent).Text(FText::FromString(TEXT("Main menu")))
							]
						]
					];
					PlayPage->AddSlot()[SAssignNew(Row, SWrapBox).UseAllottedSize(true)];
				}
				const FString Game = Entry.Key, Level = Entry.Value;
				Row->AddSlot().Padding(FMargin(0.0f, 0.0f, 6.0f, 6.0f))
				[
					SNew(SButton)
					.ContentPadding(FMargin(10.0f, 4.0f))
					.OnClicked_Lambda([this, Game, Level]()
					{
						FNoolithSettings::Save();
						FNoolithLevelMenu::OpenLevel(Owner.Get(), Game, Level);
						return FReply::Handled();
					})
					[
						SNew(STextBlock).Font(MenuFont(12)).Text(FText::FromString(Level))
					]
				];
			}
		}

		/** bRescan: look for installed games again (opening the page), not just at the last scan. */
		void RebuildInstallPage(bool bRescan = false)
		{
			InstallPage->ClearChildren();
			InstallPage->AddSlot().Padding(FMargin(0.0f, 0.0f, 0.0f, 12.0f))[Heading(TEXT("Install games"))];
			InstallPage->AddSlot().Padding(FMargin(0.0f, 0.0f, 0.0f, 12.0f))
			[
				SNew(STextBlock).Font(MenuFont(11)).ColorAndOpacity(MenuDim).AutoWrapText(true)
				.Text(FText::FromString(TEXT("Your S.T.A.L.K.E.R. games found through GOG, Steam and Epic, and the game folders you added. Converting "
					"reads the game's own files and builds Noolith's data from them; nothing of the games is shipped with Noolith. Progress shows on screen.")))
			];
			// A folder the stores don't know about (S.T.A.L.K.E.R. Anomaly, a copy elsewhere): typed or pasted in.
			InstallPage->AddSlot().Padding(FMargin(0.0f, 0.0f, 0.0f, 12.0f))
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().FillWidth(1.0f).VAlign(VAlign_Center)
				[
					SAssignNew(FolderBox, SEditableTextBox)
					.Font(MenuFont(12))
					.HintText(FText::FromString(TEXT("Add a game folder, e.g. C:\\- Anomaly")))
					.Text(FText::FromString(FolderText))
					.OnTextChanged_Lambda([this](const FText& Text) { FolderText = Text.ToString(); })
					.OnTextCommitted_Lambda([this](const FText&, ETextCommit::Type Commit)
					{
						if (Commit == ETextCommit::OnEnter)
						{
							AddFolder();
						}
					})
				]
				+ SHorizontalBox::Slot().AutoWidth().Padding(FMargin(8.0f, 0.0f, 0.0f, 0.0f))
				[
					SNew(SButton)
					.ContentPadding(FMargin(10.0f, 4.0f))
					.OnClicked_Lambda([this]() { AddFolder(); return FReply::Handled(); })
					[
						SNew(STextBlock).Font(MenuFont(12)).Text(FText::FromString(TEXT("Add folder")))
					]
				]
			];
			if (!FolderMessage.IsEmpty())
			{
				InstallPage->AddSlot().Padding(FMargin(0.0f, 0.0f, 0.0f, 12.0f))
				[
					SNew(STextBlock).Font(MenuFont(11)).ColorAndOpacity(MenuDim).AutoWrapText(true).Text(FText::FromString(FolderMessage))
				];
			}
			const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(Owner.Get());
			const FString DataRoot = Assets ? FPaths::GetPath(Assets->GetGameDataDir()) : FString();
			const TArray<FString> Installed = FNoolithLevelMenu::InstalledGames(bRescan);
			if (Installed.Num() == 0)
			{
				InstallPage->AddSlot()[SNew(STextBlock).Font(MenuFont(12)).Text(FText::FromString(TEXT("No S.T.A.L.K.E.R. games found.")))];
			}
			for (const FString& Game : Installed)
			{
				const FString GameDir = FPaths::Combine(DataRoot, Game);
				InstallPage->AddSlot().Padding(FMargin(0.0f, 4.0f))
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().FillWidth(1.0f).VAlign(VAlign_Center)
					[
						SNew(STextBlock).Font(MenuFont(14)).Text(FText::FromString(Game))
					]
					+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(FMargin(12.0f, 0.0f))
					[
						SNew(STextBlock).Font(MenuFont(12)).ColorAndOpacity(MenuDim)
						.Text_Lambda([GameDir]()
						{
							if (NoolithIsConverting())
							{
								return FText::FromString(TEXT("converting..."));
							}
							switch (NoolithGetDataState(GameDir))
							{
							case ENoolithDataState::Current: return FText::FromString(TEXT("converted"));
							case ENoolithDataState::Outdated: return FText::FromString(TEXT("converted by an older version - convert again"));
							default: return FText::FromString(TEXT("not converted"));
							}
						})
					]
					+ SHorizontalBox::Slot().AutoWidth()
					[
						SNew(SButton)
						.ContentPadding(FMargin(10.0f, 4.0f))
						.IsEnabled_Lambda([]() { return !NoolithIsConverting(); })
						.OnClicked_Lambda([this, Game]()
						{
							if (APlayerController* PC = Owner.Get())
							{
								GEngine->Exec(PC->GetWorld(), *(TEXT("noolith.Convert ") + Game));
							}
							return FReply::Handled();
						})
						[
							SNew(STextBlock).Font(MenuFont(12)).Text_Lambda([GameDir]()
							{
								return FText::FromString(NoolithGetDataState(GameDir) != ENoolithDataState::Missing ? TEXT("Convert again") : TEXT("Convert"));
							})
						]
					]
				];
			}
		}

		/** The Install page's folder box: adds the folder if it holds a game, then lists it. */
		void AddFolder()
		{
			FString Name, Error;
			if (NoolithAddGameFolder(FolderText, Name, Error))
			{
				FolderMessage = FString::Printf(TEXT("Added %s."), *Name);
				FolderText.Reset();
			}
			else
			{
				FolderMessage = Error.Left(1).ToUpper() + Error.Mid(1) + TEXT(".");
			}
			// Rebuilt on the next frame: this runs inside the folder box's own event, and rebuilding the
			// page now would destroy the box while it's still handling it.
			const TWeakPtr<SNoolithMainMenu> Weak = StaticCastSharedRef<SNoolithMainMenu>(AsShared());
			FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([Weak](float)
			{
				if (const TSharedPtr<SNoolithMainMenu> Menu = Weak.Pin())
				{
					Menu->RebuildInstallPage(true);
				}
				return false;
			}));
		}

		TSharedRef<SWidget> MakeSettingsPage()
		{
			TSharedRef<SScrollBox> Page = SNew(SScrollBox);
			Page->AddSlot().Padding(FMargin(0.0f, 0.0f, 0.0f, 12.0f))[Heading(TEXT("Settings"))];
			for (const FNoolithSetting& Setting : FNoolithSettings::All())
			{
				const FNoolithSetting* S = &Setting; // FNoolithSettings::All() is static: stable
				TSharedRef<SWidget> Control = S->bToggle
					? StaticCastSharedRef<SWidget>(SNew(SCheckBox)
						.IsChecked_Lambda([S]() { return FNoolithSettings::Get(*S) >= 0.5f ? ECheckBoxState::Checked : ECheckBoxState::Unchecked; })
						.OnCheckStateChanged_Lambda([S](ECheckBoxState State)
						{
							FNoolithSettings::Set(*S, State == ECheckBoxState::Checked ? 1.0f : 0.0f);
							FNoolithSettings::Save();
						}))
					: StaticCastSharedRef<SWidget>(SNew(SBox).WidthOverride(320.0f)
						[
							SNew(SSlider)
							.Value_Lambda([S]() { return (FNoolithSettings::Get(*S) - S->Min) / FMath::Max(S->Max - S->Min, 0.0001f); })
							.OnValueChanged_Lambda([S](float Value) { FNoolithSettings::Set(*S, S->Min + Value * (S->Max - S->Min)); })
							.OnMouseCaptureEnd_Lambda([]() { FNoolithSettings::Save(); })
						]);
				Page->AddSlot().Padding(FMargin(0.0f, 6.0f))
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
					[
						SNew(SBox).WidthOverride(240.0f)[SNew(STextBlock).Font(MenuFont(13)).Text(FText::FromString(S->Label))]
					]
					+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[Control]
					+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(FMargin(12.0f, 0.0f))
					[
						SNew(STextBlock).Font(MenuFont(12)).ColorAndOpacity(MenuDim).Visibility(S->bToggle ? EVisibility::Collapsed : EVisibility::Visible)
						.Text_Lambda([S]()
						{
							const float V = FNoolithSettings::Get(*S);
							if (S->ConsoleVariable.IsEmpty())
							{
								static const TCHAR* Names[] = {TEXT("Low"), TEXT("Medium"), TEXT("High"), TEXT("Epic"), TEXT("Cinematic")};
								return FText::FromString(Names[FMath::Clamp(FMath::RoundToInt(V), 0, 4)]);
							}
							if (S->ConsoleVariable == TEXT("noolith.TimeFactor") && V < 0.0f)
							{
								return FText::FromString(TEXT("as in the game"));
							}
							return FText::FromString(FString::Printf(TEXT("%.2f"), V));
						})
					]
				];
			}
			Page->AddSlot().Padding(FMargin(0.0f, 12.0f, 0.0f, 0.0f))
			[
				SNew(STextBlock).Font(MenuFont(11)).ColorAndOpacity(MenuDim)
				.Text(FText::FromString(TEXT("Settings are saved automatically. Some apply to levels loaded afterwards.")))
			];
			return Page;
		}

		FReply OnQuit()
		{
			FNoolithSettings::Save();
			if (APlayerController* PC = Owner.Get())
			{
				UKismetSystemLibrary::QuitGame(PC, PC, EQuitPreference::Quit, false);
			}
			return FReply::Handled();
		}

		TWeakObjectPtr<APlayerController> Owner;
		TSharedPtr<SWidgetSwitcher> Pages;
		TSharedPtr<SScrollBox> PlayPage;
		TSharedPtr<SScrollBox> InstallPage;
		TSharedPtr<SEditableTextBox> FolderBox;
		FString FolderText;    // what's typed in the Install page's folder box
		FString FolderMessage; // the result of the last "Add folder"
	};
}

void ANoolithMenuHUD::BeginPlay()
{
	Super::BeginPlay();
	UGameViewportClient* Viewport = GetWorld() ? GetWorld()->GetGameViewport() : nullptr;
	if (!PlayerOwner || !Viewport)
	{
		return;
	}
	Menu = SNew(SNoolithMainMenu).Owner(PlayerOwner);
	Viewport->AddViewportWidgetContent(Menu.ToSharedRef(), 10);

	PlayerOwner->SetShowMouseCursor(true);
	FInputModeUIOnly Mode;
	Mode.SetWidgetToFocus(Menu);
	Mode.SetLockMouseToViewportBehavior(EMouseLockMode::DoNotLock);
	PlayerOwner->SetInputMode(Mode);
}

void ANoolithMenuHUD::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
	UGameViewportClient* Viewport = GetWorld() ? GetWorld()->GetGameViewport() : nullptr;
	if (Menu.IsValid() && Viewport)
	{
		Viewport->RemoveViewportWidgetContent(Menu.ToSharedRef());
	}
	Menu.Reset();
	if (PlayerOwner)
	{
		PlayerOwner->SetShowMouseCursor(false);
		PlayerOwner->SetInputMode(FInputModeGameOnly());
	}
	Super::EndPlay(EndPlayReason);
}
