#pragma once

#include "CoreMinimal.h"

/** One step of a task run on the game thread with FNoolithProgress::RunOnGameThread. */
struct FNoolithWorkItem
{
	/** Shown with the progress, e.g. "geometry" or "collision". */
	FString Stage;
	TFunction<void()> Run;
};

/**
 * Progress for long tasks, shown in the Output Log and on screen.
 *
 * Every running task gets a line on screen (in the editor viewport and in Play), refreshed each
 * frame, e.g.
 *     Loading zaton  [##########..........] 52%  collision 41/80  about 9 s left
 * and a line in the Output Log when its stage changes and every couple of seconds:
 *     Noolith: Loading zaton - collision 41/80 (52%), 12 s so far, about 9 s left
 *
 * Begin/Update/End are thread-safe, so background work (conversion) reports directly. Work that
 * has to run on the game thread (building meshes and components) should use RunOnGameThread,
 * which spreads the items over frames so the editor and the game keep drawing (a long loop on
 * the game thread freezes the screen and the Output Log until it ends).
 */
class NOOLITH_API FNoolithProgress
{
public:
	/** Starts a task and returns its id. */
	static int32 Begin(const FString& Name);

	/** Done of Total for the current stage. A new stage restarts the time estimate. */
	static void Update(int32 Task, const FString& Stage, int64 Done, int64 Total);

	/** Ends a task: logs the summary and shows it on screen for a few seconds. */
	static void End(int32 Task, const FString& Summary, bool bSuccess = true);

	/**
	 * Runs Items on the game thread, as many per frame as fit in BudgetMs (at least one), with
	 * progress. OnFinished runs after the last item and returns the summary. If Owner is given and
	 * gets destroyed (e.g. Play stops), the rest is cancelled and OnFinished isn't called.
	 */
	static void RunOnGameThread(const FString& Name, TArray<FNoolithWorkItem> Items, TFunction<FString()> OnFinished,
		const UObject* Owner = nullptr, double BudgetMs = 15.0);
};
