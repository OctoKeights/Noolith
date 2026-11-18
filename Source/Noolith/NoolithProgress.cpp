#include "NoolithProgress.h"
#include "NoolithLog.h"

#include "Containers/Ticker.h"
#include "Engine/Engine.h"
#include "Framework/Application/SlateApplication.h"
#include "Framework/Notifications/NotificationManager.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformTime.h"
#include "Misc/ScopeLock.h"
#include "UObject/WeakObjectPtrTemplates.h"

// Where progress shows:
//  - Output Log: one line when a task starts, one per finished stage ("textures 3510/3510 in 12s")
//    and one when it ends. The Output Log can't change lines it has already printed, so the live
//    numbers go to the two places below.
//  - The editor's progress indicator (status bar, bottom right, with a bar): updated in place.
//  - On-screen line (editor viewport and Play): updated in place every frame.

namespace
{
	struct FTask
	{
		FString Name;
		FString Stage;
		FString Summary;
		int64 Done = 0;
		int64 Total = 0;
		double StageStart = 0.0;
		double EndTime = 0.0;
		bool bEnded = false;
		bool bSuccess = true;
	};

	constexpr uint64 ScreenKeyBase = 0x4E4F500000000000ull; // one on-screen line per task
	constexpr double SummarySeconds = 10.0;
	constexpr int32 NotificationSteps = 1000;                 // notification bar resolution

	FCriticalSection GLock;
	TMap<int32, FTask> GTasks;
	int32 GNextTask = 1;
	bool bGTickerAdded = false;

	// Game thread only (TickDisplay)
	TMap<int32, FProgressNotificationHandle> GNotifications;

	FString Duration(double Seconds)
	{
		const int32 S = FMath::Max(0, FMath::RoundToInt(Seconds));
		if (S < 60)
		{
			return FString::Printf(TEXT("%ds"), S);
		}
		if (S < 3600)
		{
			return FString::Printf(TEXT("%dm %02ds"), S / 60, S % 60);
		}
		return FString::Printf(TEXT("%dh %02dm"), S / 3600, (S / 60) % 60);
	}

	/** "about 1m 20s left", or empty while there isn't enough to go on. */
	FString TimeLeft(const FTask& Task, double Now)
	{
		const double Elapsed = Now - Task.StageStart;
		if (Task.Done <= 0 || Task.Total <= 0 || Task.Done >= Task.Total || Elapsed < 2.0)
		{
			return FString();
		}
		return TEXT("about ") + Duration(Elapsed * static_cast<double>(Task.Total - Task.Done) / static_cast<double>(Task.Done)) + TEXT(" left");
	}

	double Fraction(const FTask& Task)
	{
		return Task.Total > 0 ? FMath::Clamp(static_cast<double>(Task.Done) / static_cast<double>(Task.Total), 0.0, 1.0) : 0.0;
	}

	/** "textures 1830/3510  about 9s left" */
	FString StageText(const FTask& Task, double Now)
	{
		FString Text;
		if (!Task.Stage.IsEmpty())
		{
			Text = FString::Printf(TEXT("%s %lld/%lld"), *Task.Stage, Task.Done, Task.Total);
		}
		const FString Left = TimeLeft(Task, Now);
		if (!Left.IsEmpty())
		{
			Text += TEXT("  ") + Left;
		}
		return Text;
	}

	FString ScreenLine(const FTask& Task, double Now)
	{
		if (Task.bEnded)
		{
			return Task.Name + (Task.bSuccess ? TEXT(" - FINISHED: ") : TEXT(" - FAILED: ")) + Task.Summary;
		}
		return FString::Printf(TEXT("%s  %d%%  %s"), *Task.Name, FMath::FloorToInt(Fraction(Task) * 100.0), *StageText(Task, Now));
	}

	/** "Noolith: Converting cop_original - textures 3510/3510 in 12s" (called with the lock held). */
	FString StageFinishedLine(const FTask& Task, double Now)
	{
		return FString::Printf(TEXT("Noolith: %s - %s %lld/%lld in %s"), *Task.Name, *Task.Stage, Task.Done, Task.Total, *Duration(Now - Task.StageStart));
	}

	void UpdateNotification(int32 Id, const FTask& Task, double Now)
	{
		if (!FSlateApplication::IsInitialized())
		{
			return;
		}
		FSlateNotificationManager& Manager = FSlateNotificationManager::Get();
		FProgressNotificationHandle* Handle = GNotifications.Find(Id);
		if (Task.bEnded)
		{
			if (Handle)
			{
				if (Task.bSuccess)
				{
					Manager.UpdateProgressNotification(*Handle, NotificationSteps, NotificationSteps, FText::FromString(Task.Name + TEXT(" - FINISHED")));
				}
				else
				{
					Manager.CancelProgressNotification(*Handle);
				}
				GNotifications.Remove(Id);
			}
			return;
		}
		// Kept below 100% until the task ends: a full bar closes the notification.
		const int32 Steps = FMath::Clamp(FMath::FloorToInt(Fraction(Task) * NotificationSteps), 0, NotificationSteps - 1);
		const FText Text = FText::FromString(Task.Name + TEXT(" - ") + StageText(Task, Now));
		if (!Handle)
		{
			GNotifications.Add(Id, Manager.StartProgressNotification(Text, NotificationSteps));
			Handle = GNotifications.Find(Id);
		}
		Manager.UpdateProgressNotification(*Handle, Steps, NotificationSteps, Text);
	}

	/** Game thread, every frame: refreshes the on-screen lines and notifications in place. */
	bool TickDisplay(float)
	{
		const double Now = FPlatformTime::Seconds();
		TArray<TPair<int32, FTask>> Snapshot;
		{
			FScopeLock Lock(&GLock);
			for (auto It = GTasks.CreateIterator(); It; ++It)
			{
				Snapshot.Emplace(It.Key(), It.Value());
				if (It.Value().bEnded && Now - It.Value().EndTime > SummarySeconds)
				{
					It.RemoveCurrent();
				}
			}
		}
		for (const TPair<int32, FTask>& Entry : Snapshot)
		{
			const FTask& Task = Entry.Value;
			UpdateNotification(Entry.Key, Task, Now);
			if (!GEngine)
			{
				continue;
			}
			const uint64 Key = ScreenKeyBase + static_cast<uint64>(Entry.Key);
			if (Task.bEnded && Now - Task.EndTime > SummarySeconds)
			{
				GEngine->RemoveOnScreenDebugMessage(Key);
				continue;
			}
			const FColor Color = !Task.bEnded ? FColor::Cyan : (Task.bSuccess ? FColor::Green : FColor::Orange);
			GEngine->AddOnScreenDebugMessage(Key, 1.0f, Color, ScreenLine(Task, Now));
		}
		return true;
	}
}

int32 FNoolithProgress::Begin(const FString& Name)
{
	int32 Id;
	{
		FScopeLock Lock(&GLock);
		Id = GNextTask++;
		FTask& Task = GTasks.Add(Id);
		Task.Name = Name;
		Task.StageStart = FPlatformTime::Seconds();
		if (!bGTickerAdded)
		{
			bGTickerAdded = true;
			FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateStatic(&TickDisplay));
		}
	}
	UE_LOG(LogNoolith, Display, TEXT("Noolith: %s - STARTED"), *Name);
	return Id;
}

void FNoolithProgress::Update(int32 TaskId, const FString& Stage, int64 Done, int64 Total)
{
	const double Now = FPlatformTime::Seconds();
	FString FinishedStage;
	{
		FScopeLock Lock(&GLock);
		FTask* Task = GTasks.Find(TaskId);
		if (!Task || Task->bEnded)
		{
			return;
		}
		if (Task->Stage != Stage)
		{
			if (!Task->Stage.IsEmpty())
			{
				FinishedStage = StageFinishedLine(*Task, Now);
			}
			Task->Stage = Stage;
			Task->StageStart = Now;
		}
		Task->Done = Done;
		Task->Total = Total;
	}
	if (!FinishedStage.IsEmpty())
	{
		UE_LOG(LogNoolith, Display, TEXT("%s"), *FinishedStage);
	}
}

TArray<FNoolithProgressState> FNoolithProgress::Running()
{
	const double Now = FPlatformTime::Seconds();
	TArray<TPair<int32, FNoolithProgressState>> Found;
	{
		FScopeLock Lock(&GLock);
		for (const TPair<int32, FTask>& Entry : GTasks)
		{
			const FTask& Task = Entry.Value;
			if (Task.bEnded)
			{
				continue;
			}
			FNoolithProgressState State;
			State.Name = Task.Name;
			State.Stage = Task.Stage;
			State.Done = Task.Done;
			State.Total = Task.Total;
			State.Fraction = static_cast<float>(Fraction(Task));
			State.TimeLeft = TimeLeft(Task, Now);
			Found.Emplace(Entry.Key, MoveTemp(State));
		}
	}
	Found.Sort([](const TPair<int32, FNoolithProgressState>& A, const TPair<int32, FNoolithProgressState>& B) { return A.Key < B.Key; });
	TArray<FNoolithProgressState> States;
	for (TPair<int32, FNoolithProgressState>& Entry : Found)
	{
		States.Add(MoveTemp(Entry.Value));
	}
	return States;
}

bool FNoolithProgress::IsAnyRunning()
{
	FScopeLock Lock(&GLock);
	for (const TPair<int32, FTask>& Entry : GTasks)
	{
		if (!Entry.Value.bEnded)
		{
			return true;
		}
	}
	return false;
}

void FNoolithProgress::End(int32 TaskId, const FString& Summary, bool bSuccess)
{
	const double Now = FPlatformTime::Seconds();
	FString Name;
	FString FinishedStage;
	{
		FScopeLock Lock(&GLock);
		FTask* Task = GTasks.Find(TaskId);
		if (!Task || Task->bEnded)
		{
			return;
		}
		if (bSuccess && !Task->Stage.IsEmpty())
		{
			FinishedStage = StageFinishedLine(*Task, Now);
		}
		Task->bEnded = true;
		Task->bSuccess = bSuccess;
		Task->Summary = Summary;
		Task->EndTime = Now;
		Name = Task->Name;
	}
	if (!FinishedStage.IsEmpty())
	{
		UE_LOG(LogNoolith, Display, TEXT("%s"), *FinishedStage);
	}
	if (bSuccess)
	{
		UE_LOG(LogNoolith, Display, TEXT("Noolith: %s - FINISHED: %s"), *Name, *Summary);
	}
	else
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s - FAILED: %s"), *Name, *Summary);
	}
}

void FNoolithProgress::RunOnGameThread(const FString& Name, TArray<FNoolithWorkItem> Items, TFunction<FString()> OnFinished,
	const UObject* Owner, double BudgetMs)
{
	struct FRun
	{
		FString Name;
		int32 Task = 0;
		TArray<FNoolithWorkItem> Items;
		TArray<int32> StageFirst; // per item: index of the first item of its stage
		TArray<int32> StageCount; // per item: number of items in its stage
		TFunction<FString()> OnFinished;
		TWeakObjectPtr<const UObject> Owner;
		bool bHasOwner = false;
		double Budget = 0.0;
		int32 Next = 0;
		double Start = 0.0;

		/** Reports item Index (0..Num) as progress within its stage. */
		void Report(int32 Index) const
		{
			if (Items.Num() == 0)
			{
				return;
			}
			const int32 Item = FMath::Min(Index, Items.Num() - 1);
			if (Index < Items.Num() && Index > 0 && StageFirst[Index] == Index)
			{
				// First item of a new stage: report the previous stage as complete first, so its
				// Output Log line shows the full count.
				FNoolithProgress::Update(Task, Items[Index - 1].Stage, StageCount[Index - 1], StageCount[Index - 1]);
			}
			const int32 Done = Index >= Items.Num() ? StageCount[Item] : Index - StageFirst[Item];
			FNoolithProgress::Update(Task, Items[Item].Stage, Done, StageCount[Item]);
		}
	};

	TSharedRef<FRun> Run = MakeShared<FRun>();
	Run->Name = Name;
	Run->Task = Begin(Name);
	Run->Items = MoveTemp(Items);
	Run->OnFinished = MoveTemp(OnFinished);
	Run->Owner = Owner;
	Run->bHasOwner = Owner != nullptr;
	Run->Budget = BudgetMs / 1000.0;
	Run->Start = FPlatformTime::Seconds();

	// Stages are runs of items with the same Stage name.
	const int32 Num = Run->Items.Num();
	Run->StageFirst.SetNum(Num);
	Run->StageCount.SetNum(Num);
	for (int32 First = 0; First < Num;)
	{
		int32 Last = First;
		while (Last + 1 < Num && Run->Items[Last + 1].Stage == Run->Items[First].Stage)
		{
			++Last;
		}
		for (int32 i = First; i <= Last; ++i)
		{
			Run->StageFirst[i] = First;
			Run->StageCount[i] = Last - First + 1;
		}
		First = Last + 1;
	}

	FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([Run](float) -> bool
	{
		const int32 Count = Run->Items.Num();
		const double Stop = FPlatformTime::Seconds() + Run->Budget;
		while (Run->Next < Count)
		{
			if (Run->bHasOwner && !Run->Owner.IsValid())
			{
				End(Run->Task, TEXT("cancelled"), false);
				return false;
			}
			Run->Report(Run->Next);
			FNoolithWorkItem& Item = Run->Items[Run->Next];
			if (Item.Run)
			{
				const double ItemStart = FNoolithLoadTimes::IsEnabled() ? FPlatformTime::Seconds() : -1.0;
				Item.Run();
				if (ItemStart >= 0.0)
				{
					FNoolithLoadTimes::Add(TEXT("stage ") + Item.Stage, FPlatformTime::Seconds() - ItemStart);
				}
			}
			Item.Run = nullptr; // release what it captured
			if (Item.Wait)
			{
				if (!Item.Wait())
				{
					break; // asked again next frame
				}
				Item.Wait = nullptr;
			}
			++Run->Next;
			if (FPlatformTime::Seconds() >= Stop)
			{
				break;
			}
		}
		Run->Report(Run->Next);
		if (Run->Next < Count)
		{
			return true; // more next frame
		}
		if (Run->bHasOwner && !Run->Owner.IsValid())
		{
			End(Run->Task, TEXT("cancelled"), false);
			return false;
		}
		const FString Summary = Run->OnFinished ? Run->OnFinished() : FString(TEXT("done"));
		const double Wall = FPlatformTime::Seconds() - Run->Start;
		End(Run->Task, FString::Printf(TEXT("%s (%s)"), *Summary, *Duration(Wall)));
		if (FNoolithLoadTimes::IsEnabled())
		{
			FNoolithLoadTimes::LogAndReset(Run->Name, Wall);
		}
		return false;
	}));
}

// ---- Load times -------------------------------------------------------------------------------

static TAutoConsoleVariable<int32> CVarNoolithLoadTimes(
	TEXT("noolith.LoadTimes"),
	0,
	TEXT("1: list in the Output Log where a level build's time went (each stage's work, and the parts of it timed in the code)."));

namespace NoolithLoadTimesState
{
	struct FPart
	{
		double Seconds = 0.0;
		double Slowest = 0.0;
		int32 Count = 0;
	};
	static FCriticalSection Lock;
	static TMap<FString, FPart> Parts;
}

bool FNoolithLoadTimes::IsEnabled()
{
	return CVarNoolithLoadTimes.GetValueOnAnyThread() != 0;
}

void FNoolithLoadTimes::Add(const FString& Part, double Seconds)
{
	FScopeLock Guard(&NoolithLoadTimesState::Lock);
	NoolithLoadTimesState::FPart& Entry = NoolithLoadTimesState::Parts.FindOrAdd(Part);
	Entry.Seconds += Seconds;
	Entry.Slowest = FMath::Max(Entry.Slowest, Seconds);
	++Entry.Count;
}

void FNoolithLoadTimes::LogAndReset(const FString& Title, double WallSeconds)
{
	TArray<TPair<FString, NoolithLoadTimesState::FPart>> Sorted;
	{
		FScopeLock Guard(&NoolithLoadTimesState::Lock);
		for (const TPair<FString, NoolithLoadTimesState::FPart>& Pair : NoolithLoadTimesState::Parts)
		{
			Sorted.Add(Pair);
		}
		NoolithLoadTimesState::Parts.Reset();
	}
	Sorted.Sort([](const TPair<FString, NoolithLoadTimesState::FPart>& A, const TPair<FString, NoolithLoadTimesState::FPart>& B)
	{
		return A.Value.Seconds > B.Value.Seconds;
	});
	double Work = 0.0;
	for (const TPair<FString, NoolithLoadTimesState::FPart>& Pair : Sorted)
	{
		if (Pair.Key.StartsWith(TEXT("stage ")))
		{
			Work += Pair.Value.Seconds;
		}
	}
	UE_LOG(LogNoolith, Display, TEXT("Noolith: %s - load times: %.2fs in all, %.2fs of it the stages' work, %.2fs between them (drawing frames, other work)"),
		*Title, WallSeconds, Work, WallSeconds - Work);
	for (const TPair<FString, NoolithLoadTimesState::FPart>& Pair : Sorted)
	{
		UE_LOG(LogNoolith, Display, TEXT("Noolith:   %-44s %8.3fs  %6d x, slowest %7.1f ms"),
			*Pair.Key, Pair.Value.Seconds, Pair.Value.Count, Pair.Value.Slowest * 1000.0);
	}
}
