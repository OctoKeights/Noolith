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
 * Progress for long tasks.
 *
 * Live numbers update in place, every frame:
 *  - a line on screen (editor viewport and Play):
 *        Converting cop_original  52%  textures 1830/3510  about 9s left
 *  - the editor's progress indicator in the status bar (bottom right), with a bar.
 * The Output Log can't change lines it has printed, so it gets one line when a task starts, one
 * per finished stage and one at the end:
 *        Noolith: Converting cop_original - STARTED
 *        Noolith: Converting cop_original - textures 3510/3510 in 12s
 *        Noolith: Converting cop_original - FINISHED: done in 43s ...
 *
 * Begin/Update/End are thread-safe, so background work (conversion) reports directly. Work that
 * has to run on the game thread (building meshes and components) should use RunOnGameThread,
 * which spreads the items over frames so the editor and the game keep drawing (a long loop on
 * the game thread freezes the screen and the Output Log until it ends).
 */
/** A running task as the loading screen shows it. */
struct FNoolithProgressState
{
	FString Name;     // "Loading jupiter"
	FString Stage;    // "geometry"
	int64 Done = 0;
	int64 Total = 0;
	float Fraction = 0.0f;
	FString TimeLeft; // "about 9s left", or empty
};

class NOOLITH_API FNoolithProgress
{
public:
	/** The tasks still running, oldest first. */
	static TArray<FNoolithProgressState> Running();

	/** Starts a task and returns its id. */
	static int32 Begin(const FString& Name);

	/** Done of Total for the current stage. A new stage restarts the time estimate. */
	static void Update(int32 Task, const FString& Stage, int64 Done, int64 Total);

	/** True while any task is running (not yet ended). */
	static bool IsAnyRunning();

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
