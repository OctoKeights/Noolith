#include "NoolithLoadingScreen.h"
#include "NoolithLog.h"
#include "NoolithCharacter.h"
#include "NoolithConversion.h"
#include "NoolithGameUi.h"
#include "NoolithLevelActor.h"
#include "NoolithProgress.h"

#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "GameFramework/GameModeBase.h"
#include "HAL/IConsoleManager.h"
#include "Kismet/GameplayStatics.h"
#include "Styling/CoreStyle.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Notifications/SProgressBar.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/SCompoundWidget.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

static TAutoConsoleVariable<int32> CVarNoolithLoadingScreen(
	TEXT("noolith.LoadingScreen"),
	1,
	TEXT("Cover the view with a loading screen (title, stage, progress bar) while a level is built. 0 = watch it being built."));

namespace
{
	const FLinearColor LoadingBackground(0.015f, 0.017f, 0.014f, 1.0f);
	const FLinearColor LoadingAccent(0.85f, 0.65f, 0.25f);
	const FLinearColor LoadingDim(0.55f, 0.55f, 0.52f);
	constexpr float FadeSeconds = 0.6f;

	FSlateFontInfo LoadingFont(int32 Size, const char* Style = "Regular")
	{
		return FCoreStyle::GetDefaultFontStyle(Style, Size);
	}

	/** "Call of Pripyat - Enhanced Edition" from "cop_ee"; "Anomaly" from "anomaly". */
	FString GameTitle(const FString& Game)
	{
		FString Short, Edition;
		if (!Game.Split(TEXT("_"), &Short, &Edition))
		{
			Short = Game;
		}
		FString Title;
		if (Short == TEXT("soc"))
		{
			Title = TEXT("Shadow of Chernobyl");
		}
		else if (Short == TEXT("cs"))
		{
			Title = TEXT("Clear Sky");
		}
		else if (Short == TEXT("cop"))
		{
			Title = TEXT("Call of Pripyat");
		}
		else if (Short == TEXT("anomaly"))
		{
			Title = TEXT("Anomaly");
		}
		else
		{
			Title = Game;
		}
		if (Edition == TEXT("ee"))
		{
			Title += TEXT(" - Enhanced Edition");
		}
		return Title;
	}

	FString LoadingScreenGame()
	{
		static const IConsoleVariable* const Var = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.Game"));
		return Var ? Var->GetString().ToLower() : FString();
	}

	/** "Jupiter" from "jupiter"; "Jupiter Underground" from "jupiter_underground". */
	FString LevelTitle(const FString& Level)
	{
		FString Title;
		bool bStart = true;
		for (const TCHAR C : Level)
		{
			if (C == TEXT('_'))
			{
				Title += TEXT(' ');
				bStart = true;
			}
			else
			{
				Title += bStart ? FChar::ToUpper(C) : C;
				bStart = false;
			}
		}
		return Title;
	}
}

/** The screen: a dark field, the level's name, and at the bottom the stage, a bar and the time left. */
class SNoolithLoadingScreen : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SNoolithLoadingScreen) {}
	SLATE_END_ARGS()

	void Construct(const FArguments&)
	{
		ChildSlot
		[
			SNew(SBorder)
			.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
			.BorderBackgroundColor(LoadingBackground)
			.Padding(0.0f)
			[
				SNew(SOverlay)
				+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Center)
				[
					SNew(SVerticalBox)
					+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center)
					[
						SAssignNew(Title, STextBlock).Font(LoadingFont(40, "Bold")).ColorAndOpacity(LoadingAccent)
					]
					+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(FMargin(0.0f, 10.0f, 0.0f, 0.0f))
					[
						SAssignNew(Subtitle, STextBlock).Font(LoadingFont(16)).ColorAndOpacity(LoadingDim)
					]
				]
				+ SOverlay::Slot().HAlign(HAlign_Fill).VAlign(VAlign_Bottom).Padding(FMargin(140.0f, 0.0f, 140.0f, 80.0f))
				[
					SNew(SVerticalBox)
					+ SVerticalBox::Slot().AutoHeight().Padding(FMargin(0.0f, 0.0f, 0.0f, 8.0f))
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().FillWidth(1.0f)
						[
							SAssignNew(Stage, STextBlock).Font(LoadingFont(14)).ColorAndOpacity(FLinearColor::White)
						]
						+ SHorizontalBox::Slot().AutoWidth()
						[
							SAssignNew(TimeLeft, STextBlock).Font(LoadingFont(14)).ColorAndOpacity(LoadingDim)
						]
					]
					+ SVerticalBox::Slot().AutoHeight()
					[
						SNew(SBox).HeightOverride(10.0f)
						[
							SAssignNew(Bar, SProgressBar)
							.Percent(0.0f)
							.BorderPadding(FVector2D::ZeroVector)
							.FillColorAndOpacity(LoadingAccent)
						]
					]
				]
			]
		];
	}

	void Set(const FString& InTitle, const FString& InSubtitle, const FString& InStage, float Fraction, const FString& InTimeLeft)
	{
		Title->SetText(FText::FromString(InTitle));
		Subtitle->SetText(FText::FromString(InSubtitle));
		Stage->SetText(FText::FromString(InStage));
		TimeLeft->SetText(FText::FromString(InTimeLeft));
		Bar->SetPercent(Fraction);
	}

private:
	TSharedPtr<STextBlock> Title, Subtitle, Stage, TimeLeft;
	TSharedPtr<SProgressBar> Bar;
};

bool UNoolithLoadingScreenSubsystem::DoesSupportWorldType(const EWorldType::Type WorldType) const
{
	return WorldType == EWorldType::Game || WorldType == EWorldType::PIE;
}

TStatId UNoolithLoadingScreenSubsystem::GetStatId() const
{
	RETURN_QUICK_DECLARE_CYCLE_STAT(UNoolithLoadingScreenSubsystem, STATGROUP_Tickables);
}

void UNoolithLoadingScreenSubsystem::Deinitialize()
{
	Hide();
	Super::Deinitialize();
}

bool UNoolithLoadingScreenSubsystem::ShouldShow() const
{
	if (CVarNoolithLoadingScreen.GetValueOnGameThread() == 0)
	{
		return false;
	}
	// The player is held out of the world from the level map's start until a level is built under
	// it; the game's conversion, when one is needed first, runs during that time too.
	const ANoolithCharacter* Player = ANoolithCharacter::GetLocal(GetWorld());
	const UNoolithGameUiSubsystem* GameUi = UNoolithGameUiSubsystem::Get(GetWorld());
	return Player && Player->IsWaitingForLevel() && !(GameUi && GameUi->IsMenuActive());
}

void UNoolithLoadingScreenSubsystem::Show()
{
	UGameViewportClient* Viewport = GetWorld() ? GetWorld()->GetGameViewport() : nullptr;
	if (Screen.IsValid() || !Viewport)
	{
		return;
	}
	Screen = SNew(SNoolithLoadingScreen);
	Viewport->AddViewportWidgetContent(Screen.ToSharedRef(), 100); // over the level picker
	Opacity = 1.0f;
}

void UNoolithLoadingScreenSubsystem::Hide()
{
	UGameViewportClient* Viewport = GetWorld() ? GetWorld()->GetGameViewport() : nullptr;
	if (Screen.IsValid() && Viewport)
	{
		Viewport->RemoveViewportWidgetContent(Screen.ToSharedRef());
	}
	Screen.Reset();
}

void UNoolithLoadingScreenSubsystem::Tick(float DeltaTime)
{
	UWorld* World = GetWorld();
	if (!World)
	{
		return;
	}
	if (!ShouldShow())
	{
		// The level is ready: fade out over it.
		if (Screen.IsValid())
		{
			Opacity -= DeltaTime / FadeSeconds;
			if (Opacity <= 0.0f)
			{
				Hide();
			}
			else
			{
				Screen->SetRenderOpacity(Opacity);
			}
		}
		return;
	}
	Show();
	if (!Screen.IsValid())
	{
		return;
	}
	Screen->SetRenderOpacity(1.0f);

	// The level: from the one being built, else the one the main menu asked for.
	FString Level;
	for (TActorIterator<ANoolithLevelActor> It(World); It; ++It)
	{
		Level = It->GetLevelName();
		break;
	}
	if (Level.IsEmpty())
	{
		if (const AGameModeBase* GameMode = World->GetAuthGameMode())
		{
			Level = UGameplayStatics::ParseOption(GameMode->OptionsString, TEXT("NoolithLevel"));
		}
	}
	const FString Title = Level.IsEmpty() ? TEXT("Loading") : LevelTitle(Level);
	const FString Subtitle = GameTitle(LoadingScreenGame());

	// The stage and bar: the task running now (converting the game, then loading the level).
	FString StageText, TimeLeft;
	float Fraction = 0.0f;
	const TArray<FNoolithProgressState> Tasks = FNoolithProgress::Running();
	if (Tasks.Num() > 0)
	{
		const FNoolithProgressState& Task = Tasks.Last();
		StageText = Task.Name;
		if (!Task.Stage.IsEmpty())
		{
			StageText += FString::Printf(TEXT(" - %s %lld/%lld"), *Task.Stage, Task.Done, Task.Total);
		}
		Fraction = Task.Fraction;
		TimeLeft = Task.TimeLeft;
	}
	else
	{
		StageText = NoolithIsConverting() ? TEXT("Converting the game") : TEXT("Preparing");
	}
	Screen->Set(Title, Subtitle, StageText, Fraction, TimeLeft);
}
