#include "NoolithDebugHUD.h"
#include "NoolithLevelMenu.h"

#include "GameFramework/PlayerController.h"

#include "Engine/Canvas.h"
#include "Engine/Texture.h"

void ANoolithDebugHUD::ShowTexture(UTexture* Texture, const FString& Label, bool bUseAlpha)
{
	ShownTexture = Texture;
	ShownLabel = Label;
	bShowAlpha = bUseAlpha;
}

void ANoolithDebugHUD::BeginPlay()
{
	Super::BeginPlay();
	if (PlayerOwner && PlayerOwner->IsLocalController())
	{
		LevelMenu = MakeShared<FNoolithLevelMenu>();
		LevelMenu->Show(PlayerOwner);
	}
}

void ANoolithDebugHUD::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
	if (LevelMenu)
	{
		LevelMenu->Hide();
		LevelMenu.Reset();
	}
	Super::EndPlay(EndPlayReason);
}

void ANoolithDebugHUD::DrawHUD()
{
	Super::DrawHUD();
	if (!ShownTexture || !Canvas)
	{
		return;
	}

	const float TexW = FMath::Max(1.0f, ShownTexture->GetSurfaceWidth());
	const float TexH = FMath::Max(1.0f, ShownTexture->GetSurfaceHeight());
	const float Scale = FMath::Min((Canvas->ClipX * 0.9f) / TexW, (Canvas->ClipY * 0.8f) / TexH);
	const float W = TexW * Scale;
	const float H = TexH * Scale;
	const float X = (Canvas->ClipX - W) * 0.5f;
	const float Y = (Canvas->ClipY - H) * 0.5f + 20.0f;

	DrawRect(FLinearColor(0.1f, 0.1f, 0.1f), X, Y, W, H);
	DrawTexture(ShownTexture, X, Y, W, H, 0.0f, 0.0f, 1.0f, 1.0f, FLinearColor::White,
		bShowAlpha ? BLEND_Translucent : BLEND_Opaque);

	const FString Info = FString::Printf(TEXT("%s  (%dx%d%s)"), *ShownLabel,
		static_cast<int32>(TexW), static_cast<int32>(TexH), bShowAlpha ? TEXT(", alpha") : TEXT(""));
	DrawText(Info, FLinearColor::White, 20.0f, 20.0f);
}
