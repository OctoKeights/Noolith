#include "NoolithGameUi.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithCharacter.h"
#include "NoolithCombat.h"
#include "NoolithItems.h"
#include "NoolithPlayerHud.h"
#include "NoolithEnvironment.h"
#include "NoolithLevelActor.h"
#include "NoolithLevelMenu.h"
#include "NoolithScripting.h"
#include "NoolithSound.h"

#include "NoolithScriptEngine.h"
#include "NoolithText.h"

#include "noolith.h"

#include <memory>

#include "Components/AudioComponent.h"
#include "Components/CapsuleComponent.h"
#include "GameFramework/Character.h"
#include "Misc/DateTime.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Engine/Texture2D.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "Framework/Application/SlateApplication.h"
#include "Layout/Clipping.h"
#include "GameFramework/PlayerController.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformTime.h"
#include "InputCoreTypes.h"
#include "Kismet/GameplayStatics.h"
#include "Rendering/DrawElements.h"
#include "Rendering/SlateRenderer.h"
#include "RHI.h"
#include "Styling/SlateBrush.h"
#include "TextureResource.h"
#include "UObject/StrongObjectPtr.h"
#include "Widgets/SLeafWidget.h"

namespace
{
	/** X-Ray's key name (DIK_<name>) for an Unreal key, or empty. */
	FString XrayKeyName(const FKey& Key)
	{
		static TMap<FName, FString> Names;
		if (Names.Num() == 0)
		{
			auto Add = [](const FKey& K, const TCHAR* Name) { Names.Add(K.GetFName(), Name); };
			Add(EKeys::Escape, TEXT("ESCAPE"));
			Add(EKeys::LeftMouseButton, TEXT("MOUSE1"));
			Add(EKeys::RightMouseButton, TEXT("MOUSE2"));
			Add(EKeys::MiddleMouseButton, TEXT("MOUSE3"));
			Add(EKeys::ThumbMouseButton, TEXT("MOUSE4"));
			Add(EKeys::ThumbMouseButton2, TEXT("MOUSE5"));
			Add(EKeys::Enter, TEXT("RETURN"));
			Add(EKeys::SpaceBar, TEXT("SPACE"));
			Add(EKeys::BackSpace, TEXT("BACK"));
			Add(EKeys::Tab, TEXT("TAB"));
			Add(EKeys::Up, TEXT("UP"));
			Add(EKeys::Down, TEXT("DOWN"));
			Add(EKeys::Left, TEXT("LEFT"));
			Add(EKeys::Right, TEXT("RIGHT"));
			Add(EKeys::Home, TEXT("HOME"));
			Add(EKeys::End, TEXT("END"));
			Add(EKeys::PageUp, TEXT("PRIOR"));
			Add(EKeys::PageDown, TEXT("NEXT"));
			Add(EKeys::Insert, TEXT("INSERT"));
			Add(EKeys::Delete, TEXT("DELETE"));
			Add(EKeys::LeftShift, TEXT("LSHIFT"));
			Add(EKeys::RightShift, TEXT("RSHIFT"));
			Add(EKeys::LeftControl, TEXT("LCONTROL"));
			Add(EKeys::RightControl, TEXT("RCONTROL"));
			Add(EKeys::LeftAlt, TEXT("LMENU"));
			Add(EKeys::RightAlt, TEXT("RMENU"));
			Add(EKeys::CapsLock, TEXT("CAPITAL"));
			Add(EKeys::Tilde, TEXT("GRAVE"));
			Add(EKeys::Comma, TEXT("COMMA"));
			Add(EKeys::Period, TEXT("PERIOD"));
			Add(EKeys::Slash, TEXT("SLASH"));
			Add(EKeys::Semicolon, TEXT("SEMICOLON"));
			Add(EKeys::Apostrophe, TEXT("APOSTROPHE"));
			Add(EKeys::LeftBracket, TEXT("LBRACKET"));
			Add(EKeys::RightBracket, TEXT("RBRACKET"));
			Add(EKeys::Backslash, TEXT("BACKSLASH"));
			Add(EKeys::Hyphen, TEXT("MINUS"));
			Add(EKeys::Equals, TEXT("EQUALS"));
			Add(EKeys::Pause, TEXT("PAUSE"));
			Add(EKeys::NumLock, TEXT("NUMLOCK"));
			Add(EKeys::ScrollLock, TEXT("SCROLL"));
			Add(EKeys::Multiply, TEXT("MULTIPLY"));
			Add(EKeys::Add, TEXT("ADD"));
			Add(EKeys::Subtract, TEXT("SUBTRACT"));
			Add(EKeys::Decimal, TEXT("DECIMAL"));
			Add(EKeys::Divide, TEXT("DIVIDE"));
			const FKey Digits[] = {EKeys::Zero, EKeys::One, EKeys::Two, EKeys::Three, EKeys::Four, EKeys::Five, EKeys::Six, EKeys::Seven, EKeys::Eight, EKeys::Nine};
			const FKey NumPad[] = {EKeys::NumPadZero, EKeys::NumPadOne, EKeys::NumPadTwo, EKeys::NumPadThree, EKeys::NumPadFour, EKeys::NumPadFive,
				EKeys::NumPadSix, EKeys::NumPadSeven, EKeys::NumPadEight, EKeys::NumPadNine};
			for (int32 i = 0; i < 10; ++i)
			{
				Add(Digits[i], *FString::FromInt(i));
				Add(NumPad[i], *FString::Printf(TEXT("NUMPAD%d"), i));
			}
			const FKey Functions[] = {EKeys::F1, EKeys::F2, EKeys::F3, EKeys::F4, EKeys::F5, EKeys::F6, EKeys::F7, EKeys::F8, EKeys::F9, EKeys::F10, EKeys::F11, EKeys::F12};
			for (int32 i = 0; i < 12; ++i)
			{
				Add(Functions[i], *FString::Printf(TEXT("F%d"), i + 1));
			}
			for (TCHAR C = TEXT('A'); C <= TEXT('Z'); ++C)
			{
				Add(FKey(FName(*FString::Chr(C))), *FString::Chr(C));
			}
		}
		const FString* Found = Names.Find(Key.GetFName());
		return Found ? *Found : FString();
	}

	int32 DikOf(const FKey& Key)
	{
		const FString Name = XrayKeyName(Key);
		return Name.IsEmpty() ? 0 : FNoolithScriptEngine::DikFromKeyName(Name);
	}

	FString GameOf(const UWorld* World)
	{
		static const IConsoleVariable* const Var = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.Game"));
		return Var ? Var->GetString().ToLower() : FString();
	}
}

/**
 * The widget: draws the UI core's quads, scaled from the games' 1024x768 space to its own size, and
 * hands its mouse and keys to the subsystem.
 */
class SNoolithGameUi : public SLeafWidget
{
public:
	SLATE_BEGIN_ARGS(SNoolithGameUi) {}
		SLATE_ARGUMENT(TWeakObjectPtr<UNoolithGameUiSubsystem>, Owner)
		SLATE_ARGUMENT(TWeakObjectPtr<UNoolithAssetSubsystem>, Assets)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs)
	{
		Owner = InArgs._Owner;
		Assets = InArgs._Assets;
		SetVisibility(EVisibility::Visible);
	}

	/** This frame's quads (copied: the engine's list changes every frame); the videos among them play on. */
	void SetQuads(TConstArrayView<NoolithDrawQuad> InQuads)
	{
		Quads.Reset(InQuads.Num());
		for (const NoolithDrawQuad& In : InQuads)
		{
			FQuad& Quad = Quads.AddDefaulted_GetRef();
			Quad.Texture = NoolithToString(In.texture);
			Quad.Draw = In;
			Quad.Draw.texture = NoolithStr{};
		}
		const double Now = FPlatformTime::Seconds();
		TSet<const FEntry*> Updated;
		for (const FQuad& Quad : Quads)
		{
			const FEntry* Entry = Find(Quad.Texture);
			if (Entry && Entry->Video && !Updated.Contains(Entry))
			{
				Updated.Add(Entry);
				UpdateVideo(*Entry, Now);
			}
		}
	}

	/** The size in texels of a UI texture, loading it; false if there's no such texture. */
	bool TextureSize(const FString& Texture, float& Width, float& Height)
	{
		const FEntry* Entry = Find(Texture);
		if (!Entry)
		{
			return false;
		}
		Width = Entry->Size.X;
		Height = Entry->Size.Y;
		return true;
	}

	/** Logs this frame's quads by texture: how many, where they are (UI units) and whether the texture was found. */
	void LogQuads() const
	{
		TMap<FString, int32> Counts;
		TMap<FString, FBox2f> Bounds;
		for (const FQuad& Quad : Quads)
		{
			++Counts.FindOrAdd(Quad.Texture);
			FBox2f& Box = Bounds.FindOrAdd(Quad.Texture, FBox2f(ForceInit));
			Box += FVector2f(Quad.Draw.screen.x1, Quad.Draw.screen.y1);
			Box += FVector2f(Quad.Draw.screen.x2, Quad.Draw.screen.y2);
		}
		UE_LOG(LogNoolith, Display, TEXT("UI: %d quads, %d textures"), Quads.Num(), Counts.Num());
		for (const TPair<FString, int32>& It : Counts)
		{
			const FBox2f& Box = Bounds[It.Key];
			const FEntry* Entry = Find(It.Key);
			const FString Found = !Entry ? TEXT("NOT FOUND") : Entry->Video ? TEXT("video") : FString::Printf(TEXT("%.0fx%.0f"), Entry->Size.X, Entry->Size.Y);
			UE_LOG(LogNoolith, Display, TEXT("UI: %4d x %s at %.0f,%.0f - %.0f,%.0f (%s)"), It.Value, *It.Key, Box.Min.X, Box.Min.Y, Box.Max.X, Box.Max.Y, *Found);
		}
	}

	virtual bool SupportsKeyboardFocus() const override { return true; }

	virtual FVector2D ComputeDesiredSize(float) const override { return FVector2D(1024.0f, 768.0f); }

	virtual int32 OnPaint(const FPaintArgs& Args, const FGeometry& AllottedGeometry, const FSlateRect& MyCullingRect, FSlateWindowElementList& OutDrawElements,
		int32 LayerId, const FWidgetStyle& InWidgetStyle, bool bParentEnabled) const override
	{
		const FVector2f Size = AllottedGeometry.GetLocalSize();
		const FVector2f Scale(Size.X / NOOLITH_UI_WIDTH, Size.Y / NOOLITH_UI_HEIGHT);
		const FSlateRenderTransform& Transform = AllottedGeometry.GetAccumulatedRenderTransform();

		// Consecutive quads with the same texture and clipping go in one batch.
		TArray<FSlateVertex> Verts;
		TArray<SlateIndex> Indexes;
		const FEntry* Batch = nullptr;
		bool bClipped = false;
		NoolithRect Clip = {};
		auto Flush = [&]()
		{
			if (Batch && Indexes.Num() > 0)
			{
				FSlateDrawElement::MakeCustomVerts(OutDrawElements, LayerId, Batch->Handle, Verts, Indexes, nullptr, 0, 0);
			}
			Verts.Reset();
			Indexes.Reset();
			if (bClipped)
			{
				OutDrawElements.PopClip();
				bClipped = false;
			}
		};
		for (const FQuad& Drawn : Quads)
		{
			const FEntry* Entry = Find(Drawn.Texture);
			if (!Entry)
			{
				continue;
			}
			const NoolithDrawQuad& Quad = Drawn.Draw;
			const bool bSameClip = Quad.clipped == bClipped && (!bClipped || (Quad.scissor.x1 == Clip.x1 && Quad.scissor.y1 == Clip.y1 && Quad.scissor.x2 == Clip.x2 && Quad.scissor.y2 == Clip.y2));
			if (Entry != Batch || !bSameClip)
			{
				Flush();
				Batch = Entry;
				if (Quad.clipped)
				{
					Clip = Quad.scissor;
					bClipped = true;
					const FSlateRect Local(Clip.x1 * Scale.X, Clip.y1 * Scale.Y, Clip.x2 * Scale.X, Clip.y2 * Scale.Y);
					OutDrawElements.PushClip(FSlateClippingZone(AllottedGeometry.GetRenderBoundingRect(Local)));
				}
			}
			// 0xAARRGGBB
			const FColor Color(static_cast<uint8>(Quad.color >> 16), static_cast<uint8>(Quad.color >> 8), static_cast<uint8>(Quad.color), static_cast<uint8>(Quad.color >> 24));
			// Texels 0,0,-1,-1: the whole texture.
			const bool bWhole = Quad.texels.x2 < 0.0f && Quad.texels.y2 < 0.0f;
			const float U1 = bWhole ? 0.0f : Quad.texels.x1 / Entry->Size.X, V1 = bWhole ? 0.0f : Quad.texels.y1 / Entry->Size.Y;
			const float U2 = bWhole ? 1.0f : Quad.texels.x2 / Entry->Size.X, V2 = bWhole ? 1.0f : Quad.texels.y2 / Entry->Size.Y;
			// The corners clockwise from the top left, the texture turned by quarters (a vertical list's
			// icons) and the whole turned about its centre (a map's heading arrow).
			FVector2f Corners[4] = {FVector2f(Quad.screen.x1, Quad.screen.y1), FVector2f(Quad.screen.x2, Quad.screen.y1),
				FVector2f(Quad.screen.x2, Quad.screen.y2), FVector2f(Quad.screen.x1, Quad.screen.y2)};
			const FVector2f UVs[4] = {FVector2f(U1, V1), FVector2f(U2, V1), FVector2f(U2, V2), FVector2f(U1, V2)};
			if (Quad.angle != 0.0f)
			{
				const FVector2f Centre((Quad.screen.x1 + Quad.screen.x2) * 0.5f, (Quad.screen.y1 + Quad.screen.y2) * 0.5f);
				const float C = FMath::Cos(Quad.angle), S = FMath::Sin(Quad.angle);
				for (FVector2f& P : Corners)
				{
					const FVector2f D = P - Centre;
					P = Centre + FVector2f(D.X * C - D.Y * S, D.X * S + D.Y * C);
				}
			}
			const int32 Turn = ((Quad.turn % 4) + 4) % 4;
			const SlateIndex First = static_cast<SlateIndex>(Verts.Num());
			for (int32 Corner = 0; Corner < 4; ++Corner)
			{
				// Turned clockwise by Turn quarters: corner k shows the texture's corner k - Turn.
				const FVector2f& UV = UVs[(Corner - Turn + 4) % 4];
				Verts.Add(FSlateVertex::Make<ESlateVertexRounding::Disabled>(Transform, FVector2f(Corners[Corner].X * Scale.X, Corners[Corner].Y * Scale.Y), UV, Color));
			}
			Indexes.Append({First, First + 1, First + 2, First, First + 2, First + 3});
		}
		Flush();
		return LayerId + 1;
	}

	virtual FReply OnMouseMove(const FGeometry& Geometry, const FPointerEvent& Event) override
	{
		const FVector2f Ui = ToUi(Geometry, Event);
		if (UNoolithGameUiSubsystem* Subsystem = Owner.Get())
		{
			Subsystem->MouseMove(Ui.X, Ui.Y);
		}
		return FReply::Handled();
	}

	virtual FReply OnMouseButtonDown(const FGeometry& Geometry, const FPointerEvent& Event) override
	{
		return MouseButton(Geometry, Event, true);
	}

	virtual FReply OnMouseButtonUp(const FGeometry& Geometry, const FPointerEvent& Event) override
	{
		return MouseButton(Geometry, Event, false);
	}

	virtual FReply OnMouseButtonDoubleClick(const FGeometry& Geometry, const FPointerEvent& Event) override
	{
		return MouseButton(Geometry, Event, true); // the core tells a double click by its clock
	}

	virtual FReply OnMouseWheel(const FGeometry&, const FPointerEvent& Event) override
	{
		if (UNoolithGameUiSubsystem* Subsystem = Owner.Get())
		{
			Subsystem->MouseWheel(Event.GetWheelDelta());
		}
		return FReply::Handled();
	}

	virtual FReply OnKeyDown(const FGeometry&, const FKeyEvent& Event) override
	{
		if (Event.IsRepeat())
		{
			return FReply::Handled();
		}
		return KeyEvent(Event, true);
	}

	virtual FReply OnKeyUp(const FGeometry&, const FKeyEvent& Event) override
	{
		return KeyEvent(Event, false);
	}

	virtual FReply OnKeyChar(const FGeometry&, const FCharacterEvent& Event) override
	{
		const TCHAR C = Event.GetCharacter();
		if (C >= 32 && C != 127)
		{
			if (UNoolithGameUiSubsystem* Subsystem = Owner.Get())
			{
				Subsystem->TextInput(FString::Chr(C));
			}
		}
		return FReply::Handled();
	}

private:
	using FVideoPtr = std::unique_ptr<NoolithVideo, decltype(&noolith_video_free)>;

	/** A quad of the frame, its texture's name kept (the engine's text goes with its next list). */
	struct FQuad
	{
		FString Texture;
		NoolithDrawQuad Draw = {}; // Draw.texture isn't kept: use Texture
	};

	struct FEntry
	{
		TSharedPtr<FSlateBrush> Brush;
		FSlateResourceHandle Handle;
		FVector2f Size = FVector2f(1.0f, 1.0f);
		// A video (X-Ray plays "<texture>.ogm" in place of the texture): decoded into its own texture.
		FVideoPtr Video{nullptr, &noolith_video_free};
		TStrongObjectPtr<UTexture2D> VideoTexture;
		mutable double VideoStart = 0.0, VideoShown = 0.0;
	};

	/** The video for a texture name, if the game has "textures/<name>.ogm" (X-Ray looks for it first). */
	static FVideoPtr OpenVideo(const FString& DataDir, const FString& Texture)
	{
		const FString Base = FPaths::Combine(DataDir, TEXT("textures"), Texture.Replace(TEXT("\\"), TEXT("/")).ToLower());
		const FString File = Base + TEXT(".ogm");
		FVideoPtr Video(nullptr, &noolith_video_free);
		if (DataDir.IsEmpty() || !IFileManager::Get().FileExists(*File))
		{
			return Video;
		}
		TArray<uint8> Bytes;
		if (!FFileHelper::LoadFileToArray(Bytes, *File))
		{
			return Video;
		}
		Video.reset(noolith_video_open(NoolithStr{reinterpret_cast<const char*>(Bytes.GetData()), static_cast<size_t>(Bytes.Num())}));
		if (!Video)
		{
			UE_LOG(LogNoolith, Warning, TEXT("UI: video %s: %s"), *File, *NoolithToString(noolith_last_error()));
			return Video;
		}
		TArray<uint8> Alpha;
		if (FFileHelper::LoadFileToArray(Alpha, *(Base + TEXT("#alpha.ogm")), FILEREAD_Silent))
		{
			noolith_video_open_alpha(Video.get(), NoolithStr{reinterpret_cast<const char*>(Alpha.GetData()), static_cast<size_t>(Alpha.Num())});
		}
		return Video;
	}

	/** A transient texture the size of the video's surface, holding its first frame. */
	static UTexture2D* MakeWhiteTexture()
	{
		UTexture2D* Texture = UTexture2D::CreateTransient(1, 1, PF_B8G8R8A8);
		if (!Texture)
		{
			return nullptr;
		}
		Texture->SRGB = true;
		Texture->Filter = TF_Nearest;
		Texture->NeverStream = true;
		FTexture2DMipMap& Mip = Texture->GetPlatformData()->Mips[0];
		void* Data = Mip.BulkData.Lock(LOCK_READ_WRITE);
		const uint32 WhitePixel = 0xFFFFFFFFu;
		FMemory::Memcpy(Data, &WhitePixel, 4);
		Mip.BulkData.Unlock();
		Texture->UpdateResource();
		return Texture;
	}

	static UTexture2D* MakeVideoTexture(const NoolithVideo* Video)
	{
		UTexture2D* Texture = UTexture2D::CreateTransient(noolith_video_surface_width(Video), noolith_video_surface_height(Video), PF_B8G8R8A8);
		if (!Texture)
		{
			return nullptr;
		}
		Texture->SRGB = true;
		Texture->Filter = TF_Bilinear;
		Texture->NeverStream = true;
		FTexture2DMipMap& Mip = Texture->GetPlatformData()->Mips[0];
		void* Data = Mip.BulkData.Lock(LOCK_READ_WRITE);
		size_t PixelBytes = 0;
		const uint8_t* Pixels = noolith_video_bgra(Video, &PixelBytes);
		if (Pixels)
		{
			FMemory::Memcpy(Data, Pixels, FMath::Min<int64>(static_cast<int64>(PixelBytes), Mip.BulkData.GetBulkDataSize()));
		}
		Mip.BulkData.Unlock();
		Texture->UpdateResource();
		return Texture;
	}

	/** Brings a video to the time it has played since it was first shown, uploading a new picture. */
	static void UpdateVideo(const FEntry& Entry, double Now)
	{
		NoolithVideo* Video = Entry.Video.get();
		UTexture2D* Texture = Entry.VideoTexture.Get();
		// Off screen for a while: it carries on where it stopped (no long decode to catch up).
		if (Now - Entry.VideoShown > 0.5)
		{
			Entry.VideoStart += Now - Entry.VideoShown;
		}
		Entry.VideoShown = Now;
		const uint32 TimeMs = static_cast<uint32>(FMath::Max(0.0, Now - Entry.VideoStart) * 1000.0);
		if (!Texture || !Video || !noolith_video_update(Video, TimeMs, true))
		{
			return;
		}
		// The video's own rectangle (the rest of the surface stays black); the copy is the render thread's.
		const uint32 Pitch = static_cast<uint32>(noolith_video_surface_width(Video)) * 4u;
		size_t PixelBytes = 0;
		const uint8_t* Pixels = noolith_video_bgra(Video, &PixelBytes);
		if (!Pixels || PixelBytes == 0)
		{
			return;
		}
		uint8* Copy = static_cast<uint8*>(FMemory::Malloc(PixelBytes));
		FMemory::Memcpy(Copy, Pixels, PixelBytes);
		FUpdateTextureRegion2D* Region = new FUpdateTextureRegion2D(0, 0, 0, 0, static_cast<uint32>(noolith_video_width(Video)), static_cast<uint32>(noolith_video_height(Video)));
		Texture->UpdateTextureRegions(0, 1, Region, Pitch, 4, Copy, [](uint8* Data, const FUpdateTextureRegion2D* Regions)
		{
			FMemory::Free(Data);
			delete Regions;
		});
	}

	/** The brush and size of a UI texture ("ui\ui_common"), loaded through the asset subsystem once. */
	const FEntry* Find(const FString& Texture) const
	{
		if (const TUniquePtr<FEntry>* Cached = Textures.Find(Texture))
		{
			return Cached->Get();
		}
		TUniquePtr<FEntry> Entry;
		UNoolithAssetSubsystem* AssetSubsystem = Assets.Get();
		FString Error;
		// "$white": plain colour (the crosshair's lines, X-Ray's hud\crosshair shader).
		UTexture2D* White = Texture == TEXT("$white") ? MakeWhiteTexture() : nullptr;
		FVideoPtr Video = !White && AssetSubsystem ? OpenVideo(AssetSubsystem->GetGameDataDir(), Texture) : FVideoPtr(nullptr, &noolith_video_free);
		UTexture2D* VideoTexture = Video ? MakeVideoTexture(Video.get()) : nullptr;
		UTexture* Loaded = White ? White : VideoTexture ? VideoTexture
			: AssetSubsystem ? AssetSubsystem->TryLoadTexture(TEXT("textures/") + Texture.Replace(TEXT("\\"), TEXT("/")), Error) : nullptr;
		if (UTexture2D* Texture2D = Cast<UTexture2D>(Loaded))
		{
#if WITH_EDITOR
			// A freshly imported asset is a 32x32 placeholder until the editor has built it, and the quads' texel
			// regions are divided by the size read here, so wait for the build (UI textures are few and small).
			Texture2D->BlockOnAnyAsyncBuild();
#endif
			Entry = MakeUnique<FEntry>();
			Entry->Size = FVector2f(static_cast<float>(FMath::Max(1, Texture2D->GetSizeX())), static_cast<float>(FMath::Max(1, Texture2D->GetSizeY())));
			Entry->Brush = MakeShared<FSlateBrush>();
			Entry->Brush->SetResourceObject(Texture2D);
			Entry->Brush->ImageSize = FVector2D(Entry->Size);
			Entry->Brush->DrawAs = ESlateBrushDrawType::Image;
			if (FSlateApplication::IsInitialized())
			{
				Entry->Handle = FSlateApplication::Get().GetRenderer()->GetResourceHandle(*Entry->Brush);
			}
			if (VideoTexture)
			{
				Entry->Video = MoveTemp(Video);
				Entry->VideoTexture.Reset(VideoTexture);
				Entry->VideoStart = Entry->VideoShown = FPlatformTime::Seconds();
			}
			else if (White)
			{
				Entry->VideoTexture.Reset(White); // (kept alive the same way)
			}
		}
		else
		{
			UE_LOG(LogNoolith, Warning, TEXT("UI: texture %s: %s"), *Texture, *Error);
		}
		return Textures.Add(Texture, MoveTemp(Entry)).Get();
	}

	static FVector2f ToUi(const FGeometry& Geometry, const FPointerEvent& Event)
	{
		const FVector2f Local = Geometry.AbsoluteToLocal(Event.GetScreenSpacePosition());
		const FVector2f Size = Geometry.GetLocalSize();
		return FVector2f(Local.X * NOOLITH_UI_WIDTH / FMath::Max(1.0f, Size.X), Local.Y * NOOLITH_UI_HEIGHT / FMath::Max(1.0f, Size.Y));
	}

	FReply MouseButton(const FGeometry& Geometry, const FPointerEvent& Event, bool bDown)
	{
		const FKey Key = Event.GetEffectingButton();
		const int32 Button = Key == EKeys::LeftMouseButton ? 0 : Key == EKeys::RightMouseButton ? 1 : Key == EKeys::MiddleMouseButton ? 2 : -1;
		if (Button < 0)
		{
			return FReply::Unhandled();
		}
		if (UNoolithGameUiSubsystem* Subsystem = Owner.Get())
		{
			const FVector2f Ui = ToUi(Geometry, Event);
			Subsystem->MouseMove(Ui.X, Ui.Y);
			Subsystem->MouseButton(Button, bDown);
		}
		return bDown ? FReply::Handled().SetUserFocus(AsShared(), EFocusCause::Mouse) : FReply::Handled();
	}

	FReply KeyEvent(const FKeyEvent& Event, bool bDown)
	{
		const int32 Dik = DikOf(Event.GetKey());
		if (Dik == 0)
		{
			return FReply::Unhandled();
		}
		if (UNoolithGameUiSubsystem* Subsystem = Owner.Get())
		{
			Subsystem->Key(Dik, bDown);
		}
		return FReply::Handled();
	}

	TWeakObjectPtr<UNoolithGameUiSubsystem> Owner;
	TWeakObjectPtr<UNoolithAssetSubsystem> Assets;
	TArray<FQuad> Quads;
	mutable TMap<FString, TUniquePtr<FEntry>> Textures;
};

UNoolithGameUiSubsystem* UNoolithGameUiSubsystem::Get(const UWorld* World)
{
	return World ? World->GetSubsystem<UNoolithGameUiSubsystem>() : nullptr;
}

bool UNoolithGameUiSubsystem::DoesSupportWorldType(const EWorldType::Type WorldType) const
{
	return WorldType == EWorldType::Game || WorldType == EWorldType::PIE;
}

TStatId UNoolithGameUiSubsystem::GetStatId() const
{
	RETURN_QUICK_DECLARE_CYCLE_STAT(UNoolithGameUiSubsystem, STATGROUP_Tickables);
}

void UNoolithGameUiSubsystem::Deinitialize()
{
	HideWidget();
	Super::Deinitialize();
}

FString UNoolithGameUiSubsystem::NewGameLevel(const FString& Game)
{
	// The level the games' all.spawn puts the actor on at a new game.
	if (Game.StartsWith(TEXT("soc")))
	{
		return TEXT("l01_escape");
	}
	if (Game.StartsWith(TEXT("cs")))
	{
		return TEXT("marsh");
	}
	return TEXT("zaton"); // Call of Pripyat, Anomaly
}

FNoolithScriptEngine* UNoolithGameUiSubsystem::Scripts(bool bAcquire)
{
	UNoolithScriptSubsystem* ScriptSubsystem = UNoolithScriptSubsystem::Get(GetWorld());
	if (!ScriptSubsystem)
	{
		return nullptr;
	}
	FNoolithScriptEngine* Engine = ScriptSubsystem->GetEngine();
	if (!Engine && bAcquire)
	{
		Engine = ScriptSubsystem->Acquire();
	}
	if (Engine && (Engine != HookedEngine || !Engine->ConsoleHandler)) // a new engine (one made at the old one's address too)
	{
		SetHooks(Engine);
	}
	if (!Engine)
	{
		HookedEngine = nullptr;
	}
	return Engine;
}

void UNoolithGameUiSubsystem::SetHooks(FNoolithScriptEngine* Engine)
{
	HookedEngine = Engine;
	const TWeakObjectPtr<UNoolithGameUiSubsystem> Weak(this);
	Engine->ConsoleHandler = [Weak](const FString& Command)
	{
		UNoolithGameUiSubsystem* Self = Weak.Get();
		return Self && Self->OnConsole(Command);
	};
	Engine->UiSoundHandler = [Weak](const FString& Sound)
	{
		UNoolithGameUiSubsystem* Self = Weak.Get();
		UNoolithSoundSubsystem* Sounds = Self ? UNoolithSoundSubsystem::Get(Self->GetWorld()) : nullptr;
		if (Sounds)
		{
			Sounds->Play(Sound, nullptr, 1.0f, 1.0f, false, false, true);
		}
	};
	Engine->UiTextureSize = [Weak](const FString& Texture, float& Width, float& Height)
	{
		UNoolithGameUiSubsystem* Self = Weak.Get();
		if (Self && !Self->Widget.IsValid())
		{
			Self->ShowWidget(Self->bWidgetInput);
		}
		return Self && Self->Widget.IsValid() && Self->Widget->TextureSize(Texture, Width, Height);
	};
}

bool UNoolithGameUiSubsystem::OnConsole(const FString& Command)
{
	// The commands come from a button's script, inside the menu: what closes the menu runs on the
	// next tick (as X-Ray's console runs its commands later), not under the button's own code.
	if (Command.StartsWith(TEXT("start ")) || Command == TEXT("quit") || Command.StartsWith(TEXT("load_last_save")) ||
		Command.StartsWith(TEXT("load ")) || Command.StartsWith(TEXT("save ")))
	{
		Pending.Add(Command);
		return true;
	}
	if (Command == TEXT("disconnect"))
	{
		return true; // leaving a game: the menu stays up over the level
	}
	if (Command == TEXT("vid_restart") || Command == TEXT("snd_restart") || Command.StartsWith(TEXT("cfg_save")))
	{
		return true;
	}
	return false;
}

bool UNoolithGameUiSubsystem::OpenMainMenu()
{
	FNoolithScriptEngine* Engine = Scripts(true);
	if (!Engine)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: no scripts for the game's main menu (is a converted game selected?)."));
		return false;
	}
	Engine->CloseGameDialogs();
	ShowWidget(); // first: the menu's statics ask the widget for their textures' sizes
	if (!Engine->ShowMainMenu(true))
	{
		HideWidget();
		return false;
	}
	return true;
}

void UNoolithGameUiSubsystem::CloseMainMenu()
{
	if (FNoolithScriptEngine* Engine = Scripts(false))
	{
		Engine->ShowMainMenu(false);
	}
	HideWidget();
}

void UNoolithGameUiSubsystem::LogQuads() const
{
	if (Widget.IsValid())
	{
		Widget->LogQuads();
	}
	else
	{
		UE_LOG(LogNoolith, Display, TEXT("UI: no widget is shown"));
	}
}

void UNoolithGameUiSubsystem::PressKey(const FString& Name)
{
	const FString Upper = Name.ToUpper();
	const int32 Dik = FNoolithScriptEngine::DikFromKeyName(Upper);
	FNoolithScriptEngine* Engine = Scripts(false);
	if (Dik == 0 || !Engine)
	{
		UE_LOG(LogNoolith, Warning, TEXT("UI: no key named %s, or no scripts"), *Name);
		return;
	}
	if (Engine->IsMainMenuActive() || Engine->IsGameDialogOpen())
	{
		Key(Dik, true);
		Key(Dik, false);
	}
	else if (!Engine->GameUiKey(Dik, true) && Upper == TEXT("ESCAPE"))
	{
		Engine->ExecuteConsole(TEXT("main_menu on"));
	}
}

bool UNoolithGameUiSubsystem::IsMenuActive() const
{
	const UNoolithScriptSubsystem* ScriptSubsystem = UNoolithScriptSubsystem::Get(GetWorld());
	const FNoolithScriptEngine* Engine = ScriptSubsystem ? ScriptSubsystem->GetEngine() : nullptr;
	return Engine && Engine->IsMainMenuActive();
}

bool UNoolithGameUiSubsystem::LevelLoaded() const
{
	for (TActorIterator<ANoolithLevelActor> It(GetWorld()); It; ++It)
	{
		if (!It->IsBuilding())
		{
			return true;
		}
	}
	return false;
}

void UNoolithGameUiSubsystem::ShowWidget(bool bInput)
{
	UWorld* World = GetWorld();
	UGameViewportClient* Viewport = World ? World->GetGameViewport() : nullptr;
	if (!Viewport)
	{
		return;
	}
	if (!Widget.IsValid())
	{
		Widget = SNew(SNoolithGameUi).Owner(this).Assets(UNoolithAssetSubsystem::Get(World));
		Viewport->AddViewportWidgetContent(Widget.ToSharedRef(), 50); // over the level picker, under the loading screen
		bWidgetInput = !bInput; // set below
		HeldKeys.Reset();
	}
	if (bWidgetInput == bInput)
	{
		return;
	}
	bWidgetInput = bInput;
	APlayerController* PC = World->GetFirstPlayerController();
	if (bInput)
	{
		// A menu or dialog: the mouse and keys are the UI's, the player stops.
		Widget->SetVisibility(EVisibility::Visible);
		if (PC)
		{
			FInputModeUIOnly Mode;
			Mode.SetWidgetToFocus(Widget);
			Mode.SetLockMouseToViewportBehavior(EMouseLockMode::LockOnCapture);
			PC->SetInputMode(Mode);
			PC->SetShowMouseCursor(true);
			PC->FlushPressedKeys();
		}
	}
	else
	{
		// The HUD: drawn over the level, the input stays the player's.
		Widget->SetVisibility(EVisibility::HitTestInvisible);
		if (PC)
		{
			PC->SetInputMode(FInputModeGameOnly());
			PC->SetShowMouseCursor(false);
		}
		HeldKeys.Reset();
	}
}

void UNoolithGameUiSubsystem::StopMusic()
{
	for (const TWeakObjectPtr<UAudioComponent>& Track : Music)
	{
		if (UAudioComponent* Playing = Track.Get())
		{
			Playing->Stop();
		}
	}
	Music.Reset();
}

void UNoolithGameUiSubsystem::UpdateMusic(FNoolithScriptEngine* Engine)
{
	// CMMSound::music_Update: when nothing plays, the next track (any of them when random; a
	// "<name>.ogg", or Shadow of Chernobyl's "<name>_l.ogg" and "<name>_r.ogg" pair).
	for (const TWeakObjectPtr<UAudioComponent>& Track : Music)
	{
		if (Track.IsValid() && Track->IsPlaying())
		{
			return;
		}
	}
	Music.Reset();
	bool bRandom = false;
	const TArray<FString> Tracks = Engine->GetMenuMusic(bRandom);
	UNoolithSoundSubsystem* Sounds = UNoolithSoundSubsystem::Get(GetWorld());
	if (Tracks.Num() == 0 || !Sounds)
	{
		return;
	}
	const int32 Index = bRandom && Tracks.Num() > 1 ? FMath::RandRange(0, Tracks.Num() - 1) : (LastTrack + 1) % Tracks.Num();
	LastTrack = Index;
	const FString& Track = Tracks[Index];
	if (UAudioComponent* Stereo = Sounds->Play(Track, nullptr, 1.0f, 1.0f, false, false, true))
	{
		Music.Add(Stereo);
		return;
	}
	UAudioComponent* Left = Sounds->Play(Track + TEXT("_l"), nullptr, 1.0f, 1.0f, false, false, true);
	UAudioComponent* Right = Sounds->Play(Track + TEXT("_r"), nullptr, 1.0f, 1.0f, false, false, true);
	if (Left)
	{
		Music.Add(Left);
	}
	if (Right)
	{
		Music.Add(Right);
	}
	if (!Left && !Right)
	{
		LastTrack = -2; // nothing to play: don't try every frame
	}
}

void UNoolithGameUiSubsystem::HideWidget()
{
	UWorld* World = GetWorld();
	UGameViewportClient* Viewport = World ? World->GetGameViewport() : nullptr;
	if (Widget.IsValid() && Viewport)
	{
		Viewport->RemoveViewportWidgetContent(Widget.ToSharedRef());
	}
	if (Widget.IsValid() && World)
	{
		if (APlayerController* PC = World->GetFirstPlayerController())
		{
			PC->SetInputMode(FInputModeGameOnly());
			PC->SetShowMouseCursor(false);
		}
	}
	Widget.Reset();
	bWidgetInput = false;
	HeldKeys.Reset();
	StopMusic();
	LastTrack = -1;
	if (bPausedByMenu && World)
	{
		UGameplayStatics::SetGamePaused(World, false);
		bPausedByMenu = false;
	}
}

FString UNoolithGameUiSubsystem::SaveFile(const FString& Name) const
{
	const UNoolithScriptSubsystem* ScriptSubsystem = UNoolithScriptSubsystem::Get(GetWorld());
	const FNoolithScriptEngine* Engine = ScriptSubsystem ? ScriptSubsystem->GetEngine() : nullptr;
	if (!Engine || Name.IsEmpty())
	{
		return FString();
	}
	const FNoolithUtf8 GameText(GameOf(GetWorld()));
	return FPaths::Combine(Engine->GetSavesDir(), Name + NoolithToString(noolith_saved_game_extension(GameText.Str())));
}

void UNoolithGameUiSubsystem::SaveGame(const FString& Name)
{
	UWorld* World = GetWorld();
	const FString File = SaveFile(Name);
	FString Level;
	for (TActorIterator<ANoolithLevelActor> It(World); It; ++It)
	{
		if (!It->IsBuilding())
		{
			Level = It->GetLevelName();
		}
	}
	APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	const ACharacter* Player = PC ? Cast<ACharacter>(PC->GetPawn()) : nullptr;
	if (File.IsEmpty() || Level.IsEmpty() || !Player)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: nothing to save (no level running)."));
		return;
	}
	// The text the save points at lives here until it's written.
	NoolithSavedGame Save;
	noolith_saved_game_init(&Save);
	const FNoolithUtf8 GameText(GameOf(World)), LevelText(Level);
	Save.game = GameText.Str();
	Save.level = LevelText.Str();
	FVector Feet = Player->GetActorLocation();
	if (const UCapsuleComponent* Capsule = Player->GetCapsuleComponent())
	{
		Feet.Z -= Capsule->GetScaledCapsuleHalfHeight();
	}
	Save.position[0] = Feet.X;
	Save.position[1] = Feet.Y;
	Save.position[2] = Feet.Z;
	const FRotator View = PC->GetControlRotation();
	Save.yaw = View.Yaw;
	Save.pitch = FRotator::NormalizeAxis(View.Pitch);
	FString Weather, ActorJson, WorldJson;
	if (const UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(World))
	{
		Save.time_of_day = Environment->GetTimeOfDay();
		Weather = Environment->GetWeatherName();
	}
	if (const FNoolithScriptEngine* Engine = Scripts(false))
	{
		Save.game_time = Engine->GetGameTime();
		if (Engine->HasActor())
		{
			ActorJson = Engine->GetActorJson();
			Save.actor_health = Engine->GetActorStatus().Health;
			WorldJson = Engine->GetWorldJson();
		}
	}
	const FNoolithUtf8 WeatherText(Weather), ActorText(ActorJson), WorldText(WorldJson);
	const FNoolithUtf8 RealTimeText(FDateTime::Now().ToString(TEXT("%Y-%m-%d %H:%M:%S")));
	Save.weather = WeatherText.Str();
	Save.actor = ActorText.Str();
	Save.world = WorldText.Str();
	Save.real_time = RealTimeText.Str();
	const FNoolithUtf8 Path(File);
	if (noolith_saved_game_write(Path.Str(), &Save))
	{
		UE_LOG(LogNoolith, Display, TEXT("Noolith: saved %s (%s)"), *Name, *Level);
	}
	else
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: couldn't write %s: %s"), *File, *NoolithToString(noolith_last_error()));
	}
}

void UNoolithGameUiSubsystem::LoadGame(const FString& Name)
{
	UWorld* World = GetWorld();
	const FString File = SaveFile(Name);
	NoolithSavedGame Save;
	const FNoolithUtf8 Path(File);
	const std::unique_ptr<NoolithSavedGameText, decltype(&noolith_saved_game_text_free)> SaveText(
		File.IsEmpty() ? nullptr : noolith_saved_game_read(Path.Str(), &Save), &noolith_saved_game_text_free);
	if (!SaveText)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s isn't a saved game Noolith can load."), *Name);
		return;
	}
	const FString Game = NoolithToString(Save.game);
	const FString Level = NoolithToString(Save.level);
	if (UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World))
	{
		Assets->SetNextStart(FVector(Save.position[0], Save.position[1], Save.position[2]),
			FRotator(static_cast<float>(Save.pitch), static_cast<float>(Save.yaw), 0.0f),
			static_cast<float>(Save.time_of_day), NoolithToString(Save.weather));
	}
	UE_LOG(LogNoolith, Display, TEXT("Noolith: loading %s (%s)"), *Name, *Level);
	if (FNoolithScriptEngine* Engine = Scripts(false))
	{
		// The player as saved (a save from before the inventory was kept: a new game's player).
		if (Save.actor.size == 0 || !Engine->SetActorJson(NoolithToString(Save.actor)))
		{
			Engine->NewGameActor();
		}
		// The items lying in the levels (what was dropped, what was taken).
		Engine->SetWorldJson(NoolithToString(Save.world));
	}
	CloseMainMenu();
	if (GEngine)
	{
		const FString Current = GameOf(World);
		const FString Args = Game.IsEmpty() || Game == Current ? Level : Game + TEXT(" ") + Level;
		GEngine->Exec(World, *(TEXT("noolith.LoadLevel ") + Args));
	}
}

void UNoolithGameUiSubsystem::RunPending()
{
	UWorld* World = GetWorld();
	TArray<FString> Commands = MoveTemp(Pending);
	Pending.Reset();
	for (const FString& Command : Commands)
	{
		// "start server(<save>/single/alife/load) client(localhost)": a saved game.
		FString Server;
		if (Command.StartsWith(TEXT("start ")) && Command.Split(TEXT("server("), nullptr, &Server))
		{
			Server = Server.Left(Server.Find(TEXT(")")));
			TArray<FString> Parts;
			Server.ParseIntoArray(Parts, TEXT("/"));
			if (Parts.Num() >= 4 && Parts[3] == TEXT("load"))
			{
				LoadGame(Parts[0]);
				continue;
			}
		}
		if (Command.StartsWith(TEXT("save ")))
		{
			SaveGame(Command.Mid(5).TrimStartAndEnd());
		}
		else if (Command.StartsWith(TEXT("load_last_save")))
		{
			FNoolithScriptEngine* Engine = Scripts(false);
			const FString Dir = Engine ? Engine->GetSavesDir() : FString();
			const FNoolithUtf8 DirText(Dir), GameText(GameOf(World));
			FString Last;
			noolith_saved_game_last(DirText.Str(), noolith_saved_game_extension(GameText.Str()), [](void* User, NoolithStr Text)
			{
				*static_cast<FString*>(User) = NoolithToString(Text);
			}, &Last);
			if (Last.IsEmpty())
			{
				UE_LOG(LogNoolith, Display, TEXT("Noolith: no saved game to load."));
			}
			else
			{
				LoadGame(Last);
			}
		}
		else if (Command.StartsWith(TEXT("load ")))
		{
			LoadGame(Command.Mid(5).TrimStartAndEnd());
		}
		else if (Command.StartsWith(TEXT("start ")))
		{
			// "start server(all/single/alife/new) client(localhost)": a new game.
			const FString Level = NewGameLevel(GameOf(World));
			UE_LOG(LogNoolith, Display, TEXT("Noolith: new game: %s"), *Level);
			if (FNoolithScriptEngine* Engine = Scripts(false))
			{
				Engine->NewGameActor(); // the player as the game starts them
			}
			CloseMainMenu();
			if (GEngine)
			{
				GEngine->Exec(World, *(TEXT("noolith.LoadLevel ") + Level));
			}
		}
		else if (Command == TEXT("quit"))
		{
			// Exit to Windows: back to Noolith's launcher, which has its own Quit.
			CloseMainMenu();
			FNoolithLevelMenu::OpenMainMenu(World);
		}
	}
}

void UNoolithGameUiSubsystem::Tick(float DeltaTime)
{
	UWorld* World = GetWorld();
	if (!World)
	{
		return;
	}
	RunPending();
	FNoolithScriptEngine* Engine = Scripts(false);
	const bool bActive = Engine && Engine->IsMainMenuActive();
	const bool bLevel = Engine && LevelLoaded();
	if (Engine && Engine->IsGameUiActive() != bLevel)
	{
		Engine->SetGameUiActive(bLevel); // the HUD while a level is played
	}
	if (!bActive)
	{
		if (Music.Num() > 0 || LastTrack != -1)
		{
			StopMusic(); // the menu's music ends with the menu
			LastTrack = -1;
		}
		if (bPausedByMenu)
		{
			UGameplayStatics::SetGamePaused(World, false);
			bPausedByMenu = false;
		}
		if (bLevel)
		{
			TickGame(Engine, DeltaTime);
		}
		else if (Widget.IsValid())
		{
			HideWidget();
		}
		bWasActive = false;
		return;
	}
	bWasActive = true;
	if (!Widget.IsValid() || !bWidgetInput)
	{
		StopMusic();
		LastTrack = -1;
		ShowWidget(true);
	}
	// The menu over a running level pauses it, as X-Ray does.
	if (!bPausedByMenu && LevelLoaded())
	{
		bPausedByMenu = UGameplayStatics::SetGamePaused(World, true);
	}
	for (const int32 Dik : HeldKeys)
	{
		Engine->UiKeyHold(Dik);
	}
	Engine->UiFrame(static_cast<uint32>(FPlatformTime::Seconds() * 1000.0));
	if (LastTrack != -2)
	{
		UpdateMusic(Engine);
	}
	if (Widget.IsValid())
	{
		Widget->SetQuads(Engine->GetUiDrawList());
		if (APlayerController* PC = World->GetFirstPlayerController())
		{
			PC->SetShowMouseCursor(Engine->UiNeedsCursor());
		}
	}
}

void UNoolithGameUiSubsystem::TickGame(FNoolithScriptEngine* Engine, float DeltaTime)
{
	UWorld* World = GetWorld();
	UpdateActor(Engine, DeltaTime);
	if (!Engine->IsGameDialogOpen())
	{
		PollGameKeys(Engine);
	}
	if (!Engine->IsMainMenuActive()) // Escape may have opened it
	{
		const bool bDialog = Engine->IsGameDialogOpen();
		ShowWidget(bDialog);
		if (bDialog)
		{
			for (const int32 Dik : HeldKeys)
			{
				Engine->UiKeyHold(Dik);
			}
		}
		Engine->UiFrame(static_cast<uint32>(FPlatformTime::Seconds() * 1000.0));
		if (Widget.IsValid())
		{
			Widget->SetQuads(Engine->GetUiDrawList());
		}
	}
	// Items thrown out of the inventory: into the world, where they fall.
	if (UNoolithItemSubsystem* Items = UNoolithItemSubsystem::Get(World))
	{
		for (const uint32 Id : Engine->TakeDroppedItems())
		{
			Items->SpawnWorldItem(Id);
		}
	}
}

void UNoolithGameUiSubsystem::UpdateActor(FNoolithScriptEngine* Engine, float DeltaTime)
{
	UWorld* World = GetWorld();
	ANoolithCharacter* Player = ANoolithCharacter::GetLocal(World);
	if (!Player || Player->IsWaitingForLevel() || World->IsPaused())
	{
		if (Player && Player->IsWaitingForLevel() && Player->GetHandsView())
		{
			Player->GetHandsView()->Hide();
		}
		return;
	}
	FNoolithActorMotion Motion;
	const FVector Velocity = Player->GetVelocity();
	Motion.bMoving = Velocity.Size2D() > 10.0f;
	Motion.bRunning = true; // X-Ray's normal pace is the run (accel); walking is held
	Motion.bSprinting = Motion.bMoving && Player->IsSprinting();
	Motion.bJumped = Player->TakeJumped();
	FVector Feet = Player->GetActorLocation();
	if (const UCapsuleComponent* Capsule = Player->GetCapsuleComponent())
	{
		Feet.Z -= Capsule->GetScaledCapsuleHalfHeight();
	}
	APlayerController* PC = World->GetFirstPlayerController();
	const float Yaw = PC ? PC->GetControlRotation().Yaw : Player->GetActorRotation().Yaw;
	Engine->UpdateActor(DeltaTime, Feet, Yaw, Motion);
	const FNoolithActorStatus Status = Engine->GetActorStatus();
	Player->SetMovementLimits(Status.bCantWalk || Engine->IsGameDialogOpen(), Status.bCantSprint);

	// Dead: the view sinks, and a little later the game's menu (to load a game or start again).
	Player->SetDead(Status.bDead);
	if (Status.bDead)
	{
		DeadFor += DeltaTime;
		if (DeadFor > 4.0f && !bDeathMenuShown && !Engine->IsMainMenuActive())
		{
			bDeathMenuShown = true;
			Engine->ReleaseWeapon();
			Engine->ExecuteConsole(TEXT("main_menu on"));
		}
	}
	else
	{
		DeadFor = 0.0f;
		bDeathMenuShown = false;
	}

	// The weapon in hand: the trigger, the shots, the hands, the recoil (X-Ray's CWeapon with player_hud).
	FVector Eye = Player->GetActorLocation();
	FRotator View = Player->GetActorRotation();
	if (PC)
	{
		PC->GetPlayerViewPoint(Eye, View);
	}
	FNoolithShooterState Shooter;
	Shooter.Velocity = static_cast<float>(Velocity.Size());
	Shooter.AngularVelocity = Player->GetAngularVelocity();
	Shooter.bCrouch = Player->bIsCrouched;
	Shooter.bAccelerated = Motion.bRunning || Motion.bSprinting;
	const FNoolithWeaponFrame Frame = Engine->UpdateWeapon(DeltaTime, Eye, View.Vector(), Shooter);
	if (Frame.Shots.Num() > 0)
	{
		if (UNoolithBulletSubsystem* Bullets = UNoolithBulletSubsystem::Get(World))
		{
			Bullets->Fire(Frame.Shots, Player, Engine->GetBallistics());
		}
	}
	if (UNoolithSoundSubsystem* Sounds = UNoolithSoundSubsystem::Get(World))
	{
		for (const FNoolithWeaponSound& Sound : Frame.Sounds)
		{
			Sounds->Play(Sound.Sound, nullptr, Sound.Volume); // the player's own weapon: in the head
		}
	}
	if (PC && (!FMath::IsNearlyZero(Frame.RecoilPitch) || !FMath::IsNearlyZero(Frame.RecoilYaw)))
	{
		FRotator Control = PC->GetControlRotation();
		Control.Pitch += Frame.RecoilPitch;
		Control.Yaw += Frame.RecoilYaw;
		PC->SetControlRotation(Control);
	}
	// Zoomed: X-Ray's field of view is vertical; the camera's is horizontal.
	float ZoomFov = 0.0f;
	if (Frame.ZoomFov > 0.0f)
	{
		FVector2D ViewportSize(16.0f, 9.0f);
		if (GEngine && GEngine->GameViewport)
		{
			GEngine->GameViewport->GetViewportSize(ViewportSize);
		}
		const float Aspect = ViewportSize.Y > 0.0 ? static_cast<float>(ViewportSize.X / ViewportSize.Y) : 16.0f / 9.0f;
		ZoomFov = FMath::RadiansToDegrees(2.0f * FMath::Atan(FMath::Tan(FMath::DegreesToRadians(Frame.ZoomFov) * 0.5f) * Aspect));
	}
	Player->SetZoomFov(ZoomFov);

	// The use key on a person in front of the player starts a talk (CActor::ActorUse: TryToTalk,
	// within the inventory's take distance of 2 m), on a body its search; otherwise it is the
	// items' below.
	if (const UNoolithScriptSubsystem* Scripts = UNoolithScriptSubsystem::Get(World); Scripts && Engine && Engine->PeekUseRequest())
	{
		const uint16 Person = Scripts->PersonInView(Eye, View.Vector(), 200.0f);
		if (Person != 0xFFFF && (Engine->TryTalk(Person) || Engine->TrySearch(Person)))
		{
			Engine->TakeUseRequest();
		}
	}

	// What the player can pick up, and the use key taking it.
	if (UNoolithItemSubsystem* Items = UNoolithItemSubsystem::Get(World))
	{
		Items->UpdatePickup(Engine, Player, Eye, View.Vector());
	}
	// The post-process effectors the scripts and the game have on.
	if (UNoolithEnvironmentSubsystem* Sky = UNoolithEnvironmentSubsystem::Get(World); Sky && Engine)
	{
		const FNoolithPostProcess Post = Engine->UpdatePostEffectors(DeltaTime);
		Sky->SetScriptPostProcess(Post.bActive, Post.Base, Post.Add, Post.Gray, Post.NoiseIntensity);
	}
	// The tip under the crosshair: "Speak (F)" on a person, "Search body (F)" on a body, the item's.
	if (const UNoolithScriptSubsystem* TipScripts = UNoolithScriptSubsystem::Get(World); Engine)
	{
		Engine->ShowUseTip(TipScripts ? TipScripts->PersonInView(Eye, View.Vector(), 200.0f) : static_cast<uint16>(0xFFFF));
	}

	// The hands and the item in them follow the game's hud (drawn, idle, shooting, reloading, holstered).
	if (UNoolithPlayerHudComponent* Hands = Player->GetHandsView())
	{
		if (!Engine->IsWeaponShown() || Frame.bScopeShown)
		{
			// level.show_weapon(false): a scene the scripts play without the hands. The scope's
			// picture over the screen hides them too (CWeapon::need_renderable).
			if (Hands->IsShowing())
			{
				Hands->Hide();
			}
		}
		else
		{
			Hands->Sync(*Engine);
		}
		Hands->ShowShot(Frame);
	}
}

void UNoolithGameUiSubsystem::PollGameKeys(FNoolithScriptEngine* Engine)
{
	UWorld* World = GetWorld();
	APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	if (!PC)
	{
		return;
	}
	// The player's keys, as X-Ray's IInputReceiver gets them: what the bindings make of each.
	static TArray<FKey> Keys;
	if (Keys.Num() == 0)
	{
		TArray<FKey> All;
		EKeys::GetAllKeys(All);
		for (const FKey& Key : All)
		{
			// The mouse's buttons too (kWPN_FIRE is MOUSE1, kWPN_ZOOM MOUSE2), not its axes.
			if (!Key.IsGamepadKey() && !Key.IsTouch() && !Key.IsAxis1D() && !Key.IsAxis2D() && DikOf(Key) != 0)
			{
				Keys.Add(Key);
			}
		}
	}
	for (const FKey& Key : Keys)
	{
		const int32 Dik = DikOf(Key);
		// Releases matter for the keys held (the trigger, the zoom).
		if (PC->WasInputKeyJustReleased(Key))
		{
			Engine->GameUiKey(Dik, false);
		}
		if (!PC->WasInputKeyJustPressed(Key))
		{
			continue;
		}
		if (Engine->GameUiKey(Dik, true))
		{
			continue;
		}
		// Escape (X-Ray's kQUIT): the game's menu over the paused game.
		if (Key == EKeys::Escape)
		{
			Engine->ReleaseWeapon();
			Engine->ExecuteConsole(TEXT("main_menu on"));
			return;
		}
	}
}

void UNoolithGameUiSubsystem::MouseMove(float X, float Y)
{
	if (FNoolithScriptEngine* Engine = Scripts(false))
	{
		Engine->UiMouseMove(X, Y);
	}
}

void UNoolithGameUiSubsystem::MouseButton(int32 Button, bool bDown)
{
	if (FNoolithScriptEngine* Engine = Scripts(false))
	{
		Engine->UiMouseButton(Button, bDown);
	}
}

void UNoolithGameUiSubsystem::MouseWheel(float Delta)
{
	if (FNoolithScriptEngine* Engine = Scripts(false))
	{
		Engine->UiMouseWheel(Delta);
	}
}

void UNoolithGameUiSubsystem::Key(int32 Dik, bool bDown)
{
	if (bDown)
	{
		HeldKeys.Add(Dik);
	}
	else
	{
		HeldKeys.Remove(Dik);
	}
	if (FNoolithScriptEngine* Engine = Scripts(false))
	{
		Engine->UiKey(Dik, bDown);
	}
}

void UNoolithGameUiSubsystem::TextInput(const FString& Text)
{
	if (FNoolithScriptEngine* Engine = Scripts(false))
	{
		Engine->UiTextInput(Text);
	}
}

static FAutoConsoleCommandWithWorldAndArgs GNoolithKey(
	TEXT("noolith.Key"),
	TEXT("noolith.Key <key> - press a key by X-Ray's name (I, P, 1, F1, ESCAPE, RETURN): a game key when no dialog is open, else a key in the dialog or menu."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		UNoolithGameUiSubsystem* Ui = UNoolithGameUiSubsystem::Get(World);
		if (Ui && Args.Num() > 0)
		{
			Ui->PressKey(Args[0]);
		}
	}));

static FAutoConsoleCommandWithWorld GNoolithUiQuads(
	TEXT("noolith.UiQuads"),
	TEXT("Log the game UI's quads this frame, by texture (for checking what the menu, HUD or a dialog draws)."),
	FConsoleCommandWithWorldDelegate::CreateLambda([](UWorld* World)
	{
		if (const UNoolithGameUiSubsystem* Ui = UNoolithGameUiSubsystem::Get(World))
		{
			Ui->LogQuads();
		}
	}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithMainMenu(
	TEXT("noolith.MainMenu"),
	TEXT("noolith.MainMenu [on|off] - show the game's own main menu (the current noolith.Game's), or hide it."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		UNoolithGameUiSubsystem* Ui = UNoolithGameUiSubsystem::Get(World);
		if (!Ui)
		{
			return;
		}
		const bool bOn = Args.Num() > 0 ? !(Args[0] == TEXT("off") || Args[0] == TEXT("0")) : !Ui->IsMenuActive();
		if (bOn)
		{
			Ui->OpenMainMenu();
		}
		else
		{
			Ui->CloseMainMenu();
		}
	}));
