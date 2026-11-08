#pragma once

#include "CoreMinimal.h"

class APlayerController;
class UGameViewportClient;
class SWidget;
template <typename OptionType> class SComboBox;

/**
 * Level picker in the top-right corner while playing: one dropdown of every converted level of every
 * converted game ("soc_original / l01_escape", "cop_original / zaton"). Choosing one runs
 * noolith.LoadLevel <game> <level>. Installed games that aren't converted yet are listed too; picking
 * one converts it in the background. In the editor, Shift+F1 frees the mouse to use it.
 * Shown by ANoolithDebugHUD; noolith.LevelMenu 0 hides it.
 */
class NOOLITH_API FNoolithLevelMenu : public TSharedFromThis<FNoolithLevelMenu>
{
public:
	/** Every converted game's levels as (game, level), sorted; installed games not converted yet in OutUnconverted. */
	static TArray<TPair<FString, FString>> ListLevels(const UObject* WorldContext, TArray<FString>* OutUnconverted = nullptr);

	/**
	 * Names of the installed games (NoolithDetectGameNames), from the last scan: looking through GOG,
	 * Steam and Epic takes a while, so it's done once, again when bRescan (the Install page), and
	 * again after a conversion.
	 */
	static TArray<FString> InstalledGames(bool bRescan = false);

	/** Opens Noolith's launcher map, a level through the level map, or a game's own main menu there. */
	static void OpenMainMenu(const UObject* WorldContext);
	static void OpenLevel(const UObject* WorldContext, const FString& Game, const FString& Level);
	static void OpenGame(const UObject* WorldContext, const FString& Game);

	static const TCHAR* MenuMap;
	static const TCHAR* LevelMap;

	void Show(APlayerController* Owner);
	void Hide();

private:
	void Refresh();
	void OnPicked(TSharedPtr<FString> Item);
	FText CurrentLabel() const;

	TWeakObjectPtr<APlayerController> Owner;
	TWeakObjectPtr<UGameViewportClient> Viewport;
	TSharedPtr<SWidget> Root;
	TSharedPtr<SComboBox<TSharedPtr<FString>>> Combo;
	TArray<TSharedPtr<FString>> Options;
};
