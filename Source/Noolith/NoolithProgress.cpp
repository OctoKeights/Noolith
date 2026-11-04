#include "NoolithProgress.h"
#include "Noolith.h"

#include "Containers/Ticker.h"
#include "Engine/Engine.h"
#include "HAL/PlatformTime.h"
#include "Misc/ScopeLock.h"
#include "UObject/WeakObjectPtrTemplates.h"

namespace
{
	struct FTask
	{
		FString Name;
		FString Stage;
		FString Summary;
		int64 Done = 0;
		int64 Total = 0;
		int64 StageStartDone = 0; // Done when the stage started, for the time estimate
		double StageStart = 0.0;
		double LastLog = -1.0e9;
		double EndTime = 0.0;
		bool bEnded = false;
		bool bSuccess = true;
	};

	constexpr uint64 ScreenKeyBase = 0x4E4F500000000000ull; // one on-screen line per task
	constexpr double LogInterval = 2.0;
	constexpr double SummarySeconds = 10.0;

	FCriticalSection GLock;
	TMap<int32, FTask> GTasks;
	int32 GNextTask = 1;
	bool bGTickerAdded = false;

	FString Duration(double Seconds)
	{
		const int32 S = FMath::Max(0, FMath::RoundToInt(Seconds));
		if (S < 60)
		{
			return FString::Printf(TEXT("%d s"), S);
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
		const int64 DoneInStage = Task.Done - Task.StageStartDone;
		if (DoneInStage <= 0 || Task.Total <= 0 || Task.Done >= Task.Total || Elapsed < 2.0)
		{
			return FString();
		}
		return TEXT("about ") + Duration(Elapsed * static_cast<double>(Task.Total - Task.Done) / static_cast<double>(DoneInStage)) + TEXT(" left");
	}

	double Fraction(const FTask& Task)
	{
		return Task.Total > 0 ? FMath::Clamp(static_cast<double>(Task.Done) / static_cast<double>(Task.Total), 0.0, 1.0) : 0.0;
	}

	FString Bar(double Value)
	{
		constexpr int32 Width = 20;
		const int32 Filled = FMath::Clamp(FMath::RoundToInt(Value * Width), 0, Width);
		FString Text = TEXT("[");
		for (int32 i = 0; i < Width; ++i)
		{
			Text += i < Filled ? TEXT("#") : TEXT(".");
		}
		return Text + TEXT("]");
	}

	FString ScreenLine(const FTask& Task, double Now)
	{
		if (Task.bEnded)
		{
			return Task.Name + TEXT(" - ") + Task.Summary;
		}
		FString Text = FString::Printf(TEXT("%s  %s %3d%%"), *Task.Name, *Bar(Fraction(Task)), FMath::FloorToInt(Fraction(Task) * 100.0));
		if (!Task.Stage.IsEmpty())
		{
			Text += FString::Printf(TEXT("  %s %lld/%lld"), *Task.Stage, Task.Done, Task.Total);
		}
		const FString Left = TimeLeft(Task, Now);
		if (!Left.IsEmpty())
		{
			Text += TEXT("  ") + Left;
		}
		return Text;
	}

	/** Game thread, every frame while tasks exist: refreshes the on-screen lines. */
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
		if (!GEngine)
		{
			return true;
		}
		for (const TPair<int32, FTask>& Entry : Snapshot)
		{
			const uint64 Key = ScreenKeyBase + static_cast<uint64>(Entry.Key);
			const FTask& Task = Entry.Value;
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
	UE_LOG(LogNoolith, Display, TEXT("Noolith: %s..."), *Name);
	return Id;
}

void FNoolithProgress::Update(int32 TaskId, const FString& Stage, int64 Done, int64 Total)
{
	const double Now = FPlatformTime::Seconds();
	FString LogLine;
	{
		FScopeLock Lock(&GLock);
		FTask* Task = GTasks.Find(TaskId);
		if (!Task || Task->bEnded)
		{
			return;
		}
		const bool bNewStage = Task->Stage != Stage;
		if (bNewStage)
		{
			Task->Stage = Stage;
			Task->StageStart = Now;
			Task->StageStartDone = Done;
		}
		Task->Done = Done;
		Task->Total = Total;
		if (bNewStage || Now - Task->LastLog >= LogInterval)
		{
			Task->LastLog = Now;
			LogLine = FString::Printf(TEXT("Noolith: %s - %s %lld/%lld (%d%%), %s so far"), *Task->Name, *Stage, Done, Total,
				FMath::FloorToInt(Fraction(*Task) * 100.0), *Duration(Now - Task->StageStart));
			const FString Left = TimeLeft(*Task, Now);
			if (!Left.IsEmpty())
			{
				LogLine += TEXT(", ") + Left;
			}
		}
	}
	if (!LogLine.IsEmpty())
	{
		UE_LOG(LogNoolith, Display, TEXT("%s"), *LogLine);
	}
}

void FNoolithProgress::End(int32 TaskId, const FString& Summary, bool bSuccess)
{
	FString Name;
	{
		FScopeLock Lock(&GLock);
		FTask* Task = GTasks.Find(TaskId);
		if (!Task || Task->bEnded)
		{
			return;
		}
		Task->bEnded = true;
		Task->bSuccess = bSuccess;
		Task->Summary = Summary;
		Task->EndTime = FPlatformTime::Seconds();
		Name = Task->Name;
	}
	if (bSuccess)
	{
		UE_LOG(LogNoolith, Display, TEXT("Noolith: %s - %s"), *Name, *Summary);
	}
	else
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s - %s"), *Name, *Summary);
	}
}

void FNoolithProgress::RunOnGameThread(const FString& Name, TArray<FNoolithWorkItem> Items, TFunction<FString()> OnFinished,
	const UObject* Owner, double BudgetMs)
{
	struct FRun
	{
		int32 Task = 0;
		TArray<FNoolithWorkItem> Items;
		TFunction<FString()> OnFinished;
		TWeakObjectPtr<const UObject> Owner;
		bool bHasOwner = false;
		double Budget = 0.0;
		int32 Next = 0;
		double Start = 0.0;
	};

	TSharedRef<FRun> Run = MakeShared<FRun>();
	Run->Task = Begin(Name);
	Run->Items = MoveTemp(Items);
	Run->OnFinished = MoveTemp(OnFinished);
	Run->Owner = Owner;
	Run->bHasOwner = Owner != nullptr;
	Run->Budget = BudgetMs / 1000.0;
	Run->Start = FPlatformTime::Seconds();

	FTSTicker::GetCoreTicker().AddTicker(FTickerDelegate::CreateLambda([Run](float) -> bool
	{
		const int32 Num = Run->Items.Num();
		const double Stop = FPlatformTime::Seconds() + Run->Budget;
		while (Run->Next < Num)
		{
			if (Run->bHasOwner && !Run->Owner.IsValid())
			{
				End(Run->Task, TEXT("cancelled"), false);
				return false;
			}
			FNoolithWorkItem& Item = Run->Items[Run->Next];
			Update(Run->Task, Item.Stage, Run->Next, Num);
			if (Item.Run)
			{
				Item.Run();
			}
			Item.Run = nullptr; // release what it captured
			++Run->Next;
			if (FPlatformTime::Seconds() >= Stop)
			{
				break;
			}
		}
		if (Run->Next < Num)
		{
			Update(Run->Task, Run->Items[Run->Next].Stage, Run->Next, Num);
			return true; // more next frame
		}
		if (Run->bHasOwner && !Run->Owner.IsValid())
		{
			End(Run->Task, TEXT("cancelled"), false);
			return false;
		}
		Update(Run->Task, Num > 0 ? Run->Items.Last().Stage : FString(), Num, Num);
		const FString Summary = Run->OnFinished ? Run->OnFinished() : FString(TEXT("done"));
		End(Run->Task, FString::Printf(TEXT("%s (%s)"), *Summary, *Duration(FPlatformTime::Seconds() - Run->Start)));
		return false;
	}));
}
