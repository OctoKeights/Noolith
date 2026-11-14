#include "NoolithScriptEngine.h"

#include "CoreGlobals.h"
#include "HAL/FileManager.h"
#include "Misc/ScopeLock.h"
#include "Math/RotationMatrix.h"
#include "Misc/FileHelper.h"
#include "Misc/OutputDeviceRedirector.h"
#include "Misc/Paths.h"

#include "NoolithData/AiGraph.h"
#include "NoolithData/Game/Actor.h"
#include "NoolithData/Game/Dialog.h"
#include "NoolithData/Game/PlayerHud.h"
#include "NoolithData/Game/PostProcess.h"
#include "NoolithData/Game/World.h"
#include "NoolithData/Ini.h"
#include "NoolithData/Ui/UiGame.h"
#include "NoolithData/Ui/UiHud.h"
#include "NoolithData/Ui/UiInput.h"
#include "NoolithData/Ui/UiMainMenu.h"
#include "NoolithData/Video.h"
#include "Core/ScriptCore.h"

#include <cmath>
#include <cstdlib>
#include <memory>
#include <optional>
#include <string>
#include <unordered_map>
#include <vector>

DEFINE_LOG_CATEGORY(LogNoolithScript);

namespace NoolithScriptEngineDetail
{
	std::string ToStd(const FString& Text)
	{
		const FTCHARToUTF8 Utf8(*Text);
		return std::string(Utf8.Get(), Utf8.Length());
	}

	bool IsUtf8(const std::string& Text)
	{
		for (size_t i = 0; i < Text.size();)
		{
			const uint8 C = static_cast<uint8>(Text[i]);
			const int32 Extra = C < 0x80 ? 0 : (C & 0xE0) == 0xC0 ? 1 : (C & 0xF0) == 0xE0 ? 2 : (C & 0xF8) == 0xF0 ? 3 : -1;
			if (Extra < 0 || i + Extra >= Text.size())
			{
				return false;
			}
			for (int32 k = 1; k <= Extra; ++k)
			{
				if ((static_cast<uint8>(Text[i + k]) & 0xC0) != 0x80)
				{
					return false;
				}
			}
			i += Extra + 1;
		}
		return true;
	}

	/** The scripts' text: UTF-8, or the games' own Windows-1251 (Russian) when it isn't. */
	FString ToF(const std::string& Text)
	{
		if (IsUtf8(Text))
		{
			const FUTF8ToTCHAR Converted(Text.data(), static_cast<int32>(Text.size()));
			return FString(Converted.Length(), Converted.Get());
		}
		static const uint16 High[64] = {
			0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021, 0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F,
			0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x003F, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F,
			0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7, 0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
			0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7, 0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457};
		FString Out;
		Out.Reserve(static_cast<int32>(Text.size()));
		for (const char Ch : Text)
		{
			const uint8 C = static_cast<uint8>(Ch);
			Out.AppendChar(static_cast<TCHAR>(C < 0x80 ? C : C >= 0xC0 ? 0x0410 + (C - 0xC0) : High[C - 0x80]));
		}
		return Out;
	}
}

namespace NoolithScriptEngineDetail
{
	/** The game's AI graphs, read once and kept with the persistent game (below). */
	std::shared_ptr<noolith::ai::AiGraphs> PersistentGraphs(const FString& GameDataDir);
}

/** The engine's view of Unreal: files, the log, time and the camera. */
class FNoolithScriptHost : public noolith::script::Host
{
public:
	explicit FNoolithScriptHost(FNoolithScriptEngine& InOwner) : Owner(InOwner) {}

	/** CRenderDevice's frame timing: the delta in whole milliseconds, time_global() their sum. */
	void Advance(float DeltaSeconds)
	{
		DeltaSecondsNow = FMath::Max(0.0f, DeltaSeconds);
		DeltaMs = static_cast<uint32>(FMath::RoundToInt(DeltaSecondsNow * 1000.0f));
		TimeMs += DeltaMs;
	}
	uint32 GetDeltaMs() const { return DeltaMs; }

	virtual void Log(noolith::script::LogLevel Level, const std::string& Text) override
	{
		using namespace NoolithScriptEngineDetail;
		const FString Line = ToF(Text);
		switch (Level)
		{
		case noolith::script::LogLevel::Error:
			UE_LOG(LogNoolithScript, Error, TEXT("%s"), *Line);
			// A Lua panic ends the process right after its log line: make sure the line is written.
			GLog->Flush();
			break;
		case noolith::script::LogLevel::Warning: UE_LOG(LogNoolithScript, Warning, TEXT("%s"), *Line); break;
		case noolith::script::LogLevel::Detail: UE_LOG(LogNoolithScript, Verbose, TEXT("%s"), *Line); break;
		default:
			if (Owner.PrintHandler)
			{
				Owner.PrintHandler(Line);
			}
			else
			{
				UE_LOG(LogNoolithScript, Log, TEXT("%s"), *Line);
			}
			break;
		}
	}

	virtual bool ReadFile(const std::string& Path, std::string& Text) override
	{
		// Configs (.ltx) are read again and again: every ini_file() the scripts make, and the files
		// they #include. A new game alone reads them about 4000 times (Call of Pripyat), so they're
		// kept once read, missing ones too. Converted data doesn't change while the scripts run
		// (noolith.ResetScripts starts a new host).
		const bool bConfig = Path.size() > 4 && FCStringAnsi::Stricmp(Path.c_str() + Path.size() - 4, ".ltx") == 0;
		if (bConfig)
		{
			FScopeLock Lock(&ConfigLock);
			const auto Kept = ConfigTexts.find(Path);
			if (Kept != ConfigTexts.end())
			{
				if (!Kept->second)
				{
					return false;
				}
				Text = *Kept->second;
				return true;
			}
		}
		TArray<uint8> Bytes;
		const bool bRead = FFileHelper::LoadFileToArray(Bytes, *NoolithScriptEngineDetail::ToF(Path), FILEREAD_Silent);
		if (bRead)
		{
			Text.assign(reinterpret_cast<const char*>(Bytes.GetData()), Bytes.Num());
		}
		if (bConfig)
		{
			FScopeLock Lock(&ConfigLock);
			ConfigTexts[Path] = bRead ? std::optional<std::string>(Text) : std::nullopt;
		}
		return bRead;
	}

	virtual bool FileExists(const std::string& Path) override
	{
		return IFileManager::Get().FileExists(*NoolithScriptEngineDetail::ToF(Path));
	}

	virtual std::vector<std::string> ListFiles(const std::string& Folder, const std::string& Mask) override
	{
		using namespace NoolithScriptEngineDetail;
		TArray<FString> Files;
		IFileManager::Get().FindFiles(Files, *FPaths::Combine(ToF(Folder), ToF(Mask)), true, false);
		Files.Sort();
		std::vector<std::string> Out;
		for (const FString& File : Files)
		{
			Out.push_back(ToStd(File));
		}
		return Out;
	}

	virtual uint32_t TimeGlobal() override
	{
		return TimeMs;
	}

	virtual uint64_t GameTime() override
	{
		// alife.ltx start_date (dd.mm.yyyy), the days gone by since, and the game's time of day.
		if (StartDate == 0 && Owner.Engine)
		{
			int32 Day = 1, Month = 1, Year = 2012;
			std::unique_ptr<noolith::Ini> Alife = Owner.Engine->OpenConfig("alife.ltx");
			if (const std::string* Date = Alife->ReadString("alife", "start_date"))
			{
				TArray<FString> Parts;
				NoolithScriptEngineDetail::ToF(*Date).ParseIntoArray(Parts, TEXT("."));
				if (Parts.Num() == 3)
				{
					Day = FCString::Atoi(*Parts[0]);
					Month = FCString::Atoi(*Parts[1]);
					Year = FCString::Atoi(*Parts[2]);
				}
			}
			StartDate = noolith::script::XrayGenerateTime(static_cast<uint32_t>(Year), static_cast<uint32_t>(Month), static_cast<uint32_t>(Day), 0, 0, 0);
		}
		const float Seconds = FMath::Max(0.0f, Owner.TimeOfDay ? Owner.TimeOfDay() : 9.0f * 3600.0f);
		if (Seconds + 12.0f * 3600.0f < LastSeconds)
		{
			++Days; // past midnight
		}
		LastSeconds = Seconds;
		return StartDate + static_cast<uint64_t>(Days) * 86400000ull + static_cast<uint64_t>(Seconds * 1000.0);
	}

	virtual bool ExecuteConsole(const std::string& Command) override
	{
		return Owner.ConsoleHandler && Owner.ConsoleHandler(NoolithScriptEngineDetail::ToF(Command));
	}

	virtual void PlayUiSound(const std::string& Sound) override
	{
		if (Owner.UiSoundHandler)
		{
			Owner.UiSoundHandler(NoolithScriptEngineDetail::ToF(Sound));
		}
	}

	virtual std::shared_ptr<noolith::ai::AiGraphs> Graphs() override
	{
		return NoolithScriptEngineDetail::PersistentGraphs(Owner.GetDataDir());
	}

	virtual std::string SavesDir() override
	{
		return NoolithScriptEngineDetail::ToStd(Owner.GetSavesDir());
	}

	virtual bool TextureSize(const std::string& Texture, float& Width, float& Height) override
	{
		Width = Height = 0.0f;
		return Owner.UiTextureSize && Owner.UiTextureSize(NoolithScriptEngineDetail::ToF(Texture), Width, Height);
	}

	virtual bool SetWeather(const std::string& Name, bool bNow) override
	{
		return Owner.WeatherHandler && Owner.WeatherHandler(NoolithScriptEngineDetail::ToF(Name), bNow);
	}

	virtual std::string WeatherName() override
	{
		return Owner.WeatherNameGetter ? NoolithScriptEngineDetail::ToStd(Owner.WeatherNameGetter()) : std::string();
	}

	virtual void SetInputEnabled(bool bEnabled) override
	{
		if (Owner.InputHandler)
		{
			Owner.InputHandler(bEnabled);
		}
	}

	virtual void PostProcessEffector(int Id, const std::string& File, bool bLoop) override
	{
		if (Owner.PostEffectHandler)
		{
			Owner.PostEffectHandler(Id, NoolithScriptEngineDetail::ToF(File), bLoop);
		}
	}

	// sound_object and particles_object, through the game's effects.
	static FNoolithScriptSound ToSound(const noolith::script::SoundPlay& Play)
	{
		FNoolithScriptSound Sound;
		Sound.Name = NoolithScriptEngineDetail::ToF(Play.name);
		for (const std::string& Tail : Play.tails)
		{
			Sound.Tails.Add(NoolithScriptEngineDetail::ToF(Tail));
		}
		Sound.bPositioned = Play.positioned;
		Sound.Position = FNoolithScriptEngine::FromXray(Play.position);
		Sound.bLooped = Play.looped;
		Sound.Delay = Play.delay;
		Sound.Volume = Play.volume;
		Sound.Frequency = Play.frequency;
		Sound.MinDistance = Play.minDistance;
		Sound.MaxDistance = Play.maxDistance;
		return Sound;
	}

	virtual uint32_t StartSound(const noolith::script::SoundPlay& Play) override
	{
		return Owner.Effects ? Owner.Effects->StartSound(ToSound(Play)) : 0;
	}

	virtual void UpdateSound(uint32_t Handle, const noolith::script::SoundPlay& Now) override
	{
		if (Owner.Effects)
		{
			Owner.Effects->UpdateSound(Handle, ToSound(Now));
		}
	}

	virtual void StopSound(uint32_t Handle, bool bDeferred) override
	{
		if (Owner.Effects)
		{
			Owner.Effects->StopSound(Handle, bDeferred);
		}
	}

	virtual bool SoundPlaying(uint32_t Handle) override
	{
		return Owner.Effects && Owner.Effects->IsSoundPlaying(Handle);
	}

	virtual uint32_t SoundLength(const std::string& Name) override
	{
		return Owner.Effects ? Owner.Effects->GetSoundLengthMs(NoolithScriptEngineDetail::ToF(Name)) : 0;
	}

	virtual float VideoLength(const std::string& Texture) override
	{
		// The film next to the textures ("textures/<name>.ogm"), by its own length.
		const FString File = FPaths::Combine(Owner.GetDataDir(), TEXT("textures"), NoolithScriptEngineDetail::ToF(Texture).Replace(TEXT("\\"), TEXT("/")).ToLower()) + TEXT(".ogm");
		TArray<uint8> Bytes;
		noolith::TheoraVideo Video;
		if (!noolith::TheoraVideo::Supported() || !FFileHelper::LoadFileToArray(Bytes, *File, FILEREAD_Silent)
			|| !Video.Open(std::vector<std::uint8_t>(Bytes.GetData(), Bytes.GetData() + Bytes.Num())))
		{
			return 0.0f;
		}
		return static_cast<float>(Video.DurationMs()) / 1000.0f;
	}

	virtual uint32_t StartParticles(const std::string& Name, const float Position[3]) override
	{
		return Owner.Effects ? Owner.Effects->StartParticles(NoolithScriptEngineDetail::ToF(Name), FNoolithScriptEngine::FromXray(Position)) : 0;
	}

	virtual void MoveParticles(uint32_t Handle, const float Position[3]) override
	{
		if (Owner.Effects)
		{
			Owner.Effects->MoveParticles(Handle, FNoolithScriptEngine::FromXray(Position));
		}
	}

	virtual void StopParticles(uint32_t Handle, bool bDeferred) override
	{
		if (Owner.Effects)
		{
			Owner.Effects->StopParticles(Handle, bDeferred);
		}
	}

	virtual void RemoveParticles(uint32_t Handle) override
	{
		if (Owner.Effects)
		{
			Owner.Effects->RemoveParticles(Handle);
		}
	}

	virtual bool ParticlesPlaying(uint32_t Handle) override
	{
		return Owner.Effects && Owner.Effects->AreParticlesPlaying(Handle);
	}

	virtual bool ParticlesLooped(const std::string& Name) override
	{
		return Owner.Effects && Owner.Effects->AreParticlesLooped(NoolithScriptEngineDetail::ToF(Name));
	}

	virtual noolith::script::FrameInfo Frame() override
	{
		noolith::script::FrameInfo Info;
		Info.frame = static_cast<uint32_t>(GFrameCounter);
		Info.deltaSeconds = DeltaSecondsNow;
		Info.deltaMs = DeltaMs;
		FNoolithScriptView View;
		if (Owner.Camera && Owner.Camera(View))
		{
			const FRotationMatrix Axes(View.Rotation);
			FNoolithScriptEngine::ToXray(View.Position, Info.cameraPosition);
			FNoolithScriptEngine::ToXray(Axes.GetUnitAxis(EAxis::X), Info.cameraDirection, 1.0f);
			FNoolithScriptEngine::ToXray(Axes.GetUnitAxis(EAxis::Z), Info.cameraTop, 1.0f);
			FNoolithScriptEngine::ToXray(Axes.GetUnitAxis(EAxis::Y), Info.cameraRight, 1.0f);
			if (View.ViewportSize.X > 0 && View.ViewportSize.Y > 0)
			{
				Info.width = static_cast<uint32_t>(View.ViewportSize.X);
				Info.height = static_cast<uint32_t>(View.ViewportSize.Y);
			}
			// X-Ray's fFOV is the vertical angle (its projection's height scale is cot(fFOV / 2)).
			const float HalfHorizontal = FMath::DegreesToRadians(FMath::Clamp(View.Fov, 1.0f, 179.0f) * 0.5f);
			Info.fov = FMath::RadiansToDegrees(2.0f * FMath::Atan(FMath::Tan(HalfHorizontal) * static_cast<float>(Info.height) / static_cast<float>(Info.width)));
		}
		return Info;
	}

private:
	FNoolithScriptEngine& Owner;
	/** The configs read so far, by path (unset: missing). See ReadFile. */
	std::unordered_map<std::string, std::optional<std::string>> ConfigTexts;
	FCriticalSection ConfigLock;
	uint32 TimeMs = 0;
	uint32 DeltaMs = 0;
	float DeltaSecondsNow = 0.0f;
	uint64_t StartDate = 0;
	uint32 Days = 0;
	float LastSeconds = 0.0f;
};

FNoolithScriptEngine::FNoolithScriptEngine(const FString& GameDataDir)
	: DataDir(GameDataDir)
{
	Host = MakeUnique<FNoolithScriptHost>(*this);
	Engine = MakeUnique<noolith::script::Engine>(*Host, NoolithScriptEngineDetail::ToStd(GameDataDir));
}

FNoolithScriptEngine::~FNoolithScriptEngine()
{
	// The scripts' net_destroy runs while the engine goes: the hooks must still be callable, so
	// they're taken off only after it.
	Engine.Reset();
	Host.Reset();
}

void FNoolithScriptEngine::ToXray(const FVector& V, float Out[3], float Scale)
{
	Out[0] = static_cast<float>(V.Y * Scale);
	Out[1] = static_cast<float>(V.Z * Scale);
	Out[2] = static_cast<float>(V.X * Scale);
}

FVector FNoolithScriptEngine::FromXray(const float In[3], float Scale)
{
	return FVector(In[2], In[0], In[1]) * Scale;
}

lua_State* FNoolithScriptEngine::GetState() const { return Engine && Engine->IsValid() ? Engine->State() : nullptr; }
bool FNoolithScriptEngine::Start() { return Engine && Engine->IsValid() && Engine->Start(); }
bool FNoolithScriptEngine::IsStarted() const { return Engine && Engine->IsStarted(); }
bool FNoolithScriptEngine::LoadGlobalNamespace() { return Engine && Engine->LoadGlobalNamespace(); }

bool FNoolithScriptEngine::StartGame(FString& OutError)
{
	if (!Engine || !Engine->IsValid())
	{
		OutError = TEXT("no script engine");
		return false;
	}
	bGameStarted = true;
	std::string Error;
	const bool bOk = Engine->StartGame(Error);
	OutError = NoolithScriptEngineDetail::ToF(Error);
	if (bOk)
	{
		// CGamePersistent::start_game_intro: a new game opens with the game's intro.
		Engine->StartTutorial("intro_game");
	}
	return bOk;
}

void FNoolithScriptEngine::StartProfile(int32 IntervalMs)
{
	if (Engine && Engine->IsValid())
	{
		Engine->StartProfile(IntervalMs);
	}
}

bool FNoolithScriptEngine::IsProfiling() const
{
	return Engine && Engine->IsProfiling();
}

void FNoolithScriptEngine::DropProfileGap()
{
	if (Engine && Engine->IsProfiling())
	{
		Engine->DropProfileGap();
	}
}

int32 FNoolithScriptEngine::StopProfile(FString& OutSummary, FString& OutFolded)
{
	if (!Engine || !Engine->IsProfiling())
	{
		return 0;
	}
	const noolith::script::Engine::ProfileReport Report = Engine->StopProfile();
	OutSummary = NoolithScriptEngineDetail::ToF(Report.summary);
	OutFolded = NoolithScriptEngineDetail::ToF(Report.folded);
	return Report.samples;
}

bool FNoolithScriptEngine::HasALife() const
{
	return Engine && Engine->HasALife();
}

void FNoolithScriptEngine::UpdateALife()
{
	if (Engine && Engine->IsValid())
	{
		Engine->UpdateALife(Host->GetDeltaMs());
	}
}

TArray<FNoolithALifeSwitch> FNoolithScriptEngine::TakeALifeSwitches()
{
	using namespace NoolithScriptEngineDetail;
	TArray<FNoolithALifeSwitch> Out;
	if (!Engine)
	{
		return Out;
	}
	for (const noolith::script::ALifeSwitch& S : Engine->TakeALifeSwitches())
	{
		FNoolithALifeSwitch& Switch = Out.AddDefaulted_GetRef();
		Switch.Id = S.id;
		Switch.bOnline = S.online;
		Switch.Name = ToF(S.name);
		Switch.Section = ToF(S.section);
		// The models are found by their path with backslashes, without the extension.
		Switch.Visual = ToF(S.visual).TrimStartAndEnd().Replace(TEXT("/"), TEXT("\\"));
		if (Switch.Visual.EndsWith(TEXT(".ogf"), ESearchCase::IgnoreCase))
		{
			Switch.Visual.LeftChopInline(4);
		}
		Switch.Position = FVector(S.position[2], S.position[0], S.position[1]) * 100.0;
		// X-Ray's heading turns the other way round from Unreal's yaw.
		Switch.Yaw = -FMath::RadiansToDegrees(S.heading);
		Switch.bAlive = S.alive;
		Switch.bStalker = S.stalker;
		Switch.Squad = S.squad;
		Switch.SquadIndex = S.squadIndex;
	}
	return Out;
}

TArray<FNoolithCreaturePose> FNoolithScriptEngine::GetCreaturePoses() const
{
	TArray<FNoolithCreaturePose> Out;
	if (!Engine)
	{
		return Out;
	}
	for (const noolith::script::CreaturePose& P : Engine->CreaturePoses())
	{
		FNoolithCreaturePose& Pose = Out.AddDefaulted_GetRef();
		Pose.Id = P.id;
		Pose.Position = FVector(P.position[2], P.position[0], P.position[1]) * 100.0;
		Pose.Yaw = -FMath::RadiansToDegrees(P.heading);
		Pose.Movement = P.movement;
	}
	return Out;
}

FString FNoolithScriptEngine::DescribeALife() const
{
	return Engine ? NoolithScriptEngineDetail::ToF(Engine->DescribeALife()) : FString(TEXT("no script engine"));
}

void FNoolithScriptEngine::ALifeObjectDied(uint16 Id, uint16 KillerId)
{
	if (Engine && Engine->IsValid())
	{
		Engine->ALifeDied(Id, KillerId);
	}
}

bool FNoolithScriptEngine::ProcessFile(const FString& Name, bool bWarnIfMissing)
{
	return Engine && Engine->ProcessFile(NoolithScriptEngineDetail::ToStd(Name), bWarnIfMissing);
}

bool FNoolithScriptEngine::NamespaceLoaded(const FString& Name)
{
	return Engine && Engine->NamespaceLoaded(NoolithScriptEngineDetail::ToStd(Name));
}

bool FNoolithScriptEngine::ScriptExists(const FString& Name) const
{
	return Engine && Engine->ScriptExists(NoolithScriptEngineDetail::ToStd(Name));
}

TArray<FString> FNoolithScriptEngine::GetScriptNames() const
{
	TArray<FString> Names;
	if (Engine)
	{
		for (const std::string& Name : Engine->ScriptNames())
		{
			Names.Add(NoolithScriptEngineDetail::ToF(Name));
		}
	}
	return Names;
}

bool FNoolithScriptEngine::CompileScript(const FString& Name, FString& OutError)
{
	std::string Error;
	const bool bOk = Engine && Engine->CompileScript(NoolithScriptEngineDetail::ToStd(Name), Error);
	OutError = NoolithScriptEngineDetail::ToF(Error);
	return bOk;
}

bool FNoolithScriptEngine::RunScript(const FString& Name, FString& OutError)
{
	std::string Error;
	const bool bOk = Engine && Engine->RunScript(NoolithScriptEngineDetail::ToStd(Name), Error);
	OutError = NoolithScriptEngineDetail::ToF(Error);
	return bOk;
}

bool FNoolithScriptEngine::RunString(const FString& Code, FString& OutError, TArray<FString>* OutResults)
{
	if (!Engine)
	{
		OutError = TEXT("no script engine");
		return false;
	}
	std::string Error;
	std::vector<std::string> Results;
	const bool bOk = Engine->RunString(NoolithScriptEngineDetail::ToStd(Code), Error, OutResults ? &Results : nullptr);
	OutError = NoolithScriptEngineDetail::ToF(Error);
	if (OutResults)
	{
		for (const std::string& R : Results)
		{
			OutResults->Add(NoolithScriptEngineDetail::ToF(R));
		}
	}
	return bOk;
}

bool FNoolithScriptEngine::CallFunction(const FString& Name, FString& OutError)
{
	std::string Error;
	const bool bOk = Engine && Engine->CallFunction(NoolithScriptEngineDetail::ToStd(Name), Error);
	OutError = NoolithScriptEngineDetail::ToF(Error);
	return bOk;
}

TArray<FString> FNoolithScriptEngine::GetMissingApi() const
{
	TArray<FString> Names;
	if (Engine)
	{
		for (const std::string& Name : Engine->MissingApi())
		{
			Names.Add(NoolithScriptEngineDetail::ToF(Name));
		}
	}
	return Names;
}

bool FNoolithScriptEngine::ShowMainMenu(bool bShow)
{
	return Engine && Engine->IsValid() && Engine->ActivateMainMenu(bShow);
}

bool FNoolithScriptEngine::IsMainMenuActive() const
{
	return Engine && Engine->IsMainMenuActive();
}

void FNoolithScriptEngine::ExecuteConsole(const FString& Command)
{
	if (Engine && Engine->IsValid())
	{
		Engine->ExecuteConsole(NoolithScriptEngineDetail::ToStd(Command));
	}
}

void FNoolithScriptEngine::UiFrame(uint32 TimeMs)
{
	if (Engine && Engine->IsValid())
	{
		Engine->UiFrame(TimeMs);
	}
}

const noolith::ui::DrawList* FNoolithScriptEngine::GetUiDrawList() const
{
	return Engine && Engine->HasUiContext() ? &Engine->UiContext().draw : nullptr;
}

bool FNoolithScriptEngine::UiNeedsCursor() const
{
	if (!Engine)
	{
		return false;
	}
	if (Engine->IsMainMenuActive())
	{
		return Engine->MainMenu().NeedCursor();
	}
	return IsGameDialogOpen();
}

TArray<FString> FNoolithScriptEngine::GetMenuMusic(bool& bOutRandom) const
{
	TArray<FString> Tracks;
	bOutRandom = false;
	if (Engine && Engine->HasUiContext())
	{
		const noolith::ui::Context& Context = Engine->UiContext();
		bOutRandom = Context.menuMusicRandom;
		for (const std::string& Track : Context.menuMusic)
		{
			Tracks.Add(NoolithScriptEngineDetail::ToF(Track));
		}
	}
	return Tracks;
}

namespace NoolithScriptEngineDetail
{
	/**
	 * The player of the game being played, kept outside the script engine (which starts over with
	 * every level built): the item catalogue on the game's system.ltx, the actor, and what they threw away.
	 */
	struct FPersistentGame
	{
		std::string DataDir;
		std::unique_ptr<noolith::Ini> SystemIni;
		std::unique_ptr<noolith::game::ItemCatalogue> Catalogue;
		std::unique_ptr<noolith::game::Actor> Actor;
		std::unique_ptr<noolith::game::PlayerHud> Hud; // the hands and the item in them
		std::shared_ptr<noolith::ai::AiGraphs> Graphs;
		noolith::game::BallisticsConfig Ballistics;
		noolith::game::Difficulty Difficulty = noolith::game::Difficulty::Stalker;
		float WeaponTime = 0.0f; // seconds the weapon has been updated (aim bullets)
		bool bLastMoving = false, bLastSprinting = false;
		int LastHudState = 0;
		float TimeFactor = 10.0f;
		std::vector<uint32_t> Dropped; // world items thrown out of the inventory, for the front end to place
		noolith::game::World World;    // the items lying in the levels
		bool bUseRequested = false;    // the use key since the last look
		uint32_t PickupCandidate = 0;
	};

	FPersistentGame& GameStore()
	{
		static FPersistentGame Game;
		return Game;
	}

	std::vector<uint32_t>& PersistentGameDropped() { return GameStore().Dropped; }

	FPersistentGame& PersistentGame(const FString& GameDataDir)
	{
		FPersistentGame& Game = GameStore();
		FString Dir = GameDataDir;
		while (Dir.EndsWith(TEXT("/")) || Dir.EndsWith(TEXT("\\")))
		{
			Dir.LeftChopInline(1);
		}
		const std::string Key = ToStd(Dir);
		if (Game.DataDir != Key)
		{
			Game.Actor.reset();
			Game.Hud.reset();
			Game.Catalogue.reset();
			Game.SystemIni.reset();
			Game.Graphs.reset();
			Game.Dropped.clear();
			Game.World.Clear();
			Game.PickupCandidate = 0;
			Game.DataDir = Key;
			Game.SystemIni = std::make_unique<noolith::Ini>(noolith::LoadIniFile(Key + "/configs/system.ltx"));
			Game.Catalogue = std::make_unique<noolith::game::ItemCatalogue>(Game.SystemIni.get());
			Game.Hud = std::make_unique<noolith::game::PlayerHud>(Game.SystemIni.get());
			Game.Ballistics = noolith::game::BallisticsConfig();
			Game.Ballistics.Load(*Game.SystemIni);
			// Shadow of Chernobyl's materials and ammo shoot by its own rule (manifest.json: "game": "soc").
			FString Manifest;
			if (FFileHelper::LoadFileToString(Manifest, *FPaths::Combine(Dir, TEXT("manifest.json"))))
			{
				Game.Ballistics.shadowOfChernobyl = Manifest.Contains(TEXT("\"game\": \"soc\""));
			}
			const noolith::Ini Alife = noolith::LoadIniFile(Key + "/configs/alife.ltx");
			if (const std::string* Factor = Alife.ReadString("alife", "time_factor"))
			{
				Game.TimeFactor = FMath::Max(0.0f, static_cast<float>(std::atof(Factor->c_str())));
			}
		}
		return Game;
	}

	std::shared_ptr<noolith::ai::AiGraphs> PersistentGraphs(const FString& GameDataDir)
	{
		FPersistentGame& Game = PersistentGame(GameDataDir);
		if (!Game.Graphs)
		{
			Game.Graphs = std::make_shared<noolith::ai::AiGraphs>(Game.DataDir);
		}
		return Game.Graphs;
	}

	void MakeNewActor(FPersistentGame& Game)
	{
		Game.Actor = std::make_unique<noolith::game::Actor>();
		const std::string Configs = Game.DataDir + "/configs/";
		Game.Actor->NewGame(*Game.Catalogue, [Configs](const std::string& Path, std::string& Text) { return noolith::IniReadDiskFile(Configs + Path, Text); });
		Game.Actor->SetDifficulty(Game.Difficulty);
		// (The hands follow the actor's reload themselves: PlayerHud::Follow.)
	}
}

/** The persistent actor, made for a new game when there's none; handed to the engine's game UI. */
static noolith::game::Actor* NoolithActor(const FString& DataDir, noolith::script::Engine* Engine)
{
	using namespace NoolithScriptEngineDetail;
	FPersistentGame& Game = PersistentGame(DataDir);
	if (!Game.Actor)
	{
		MakeNewActor(Game);
	}
	if (Engine && Engine->GameActor() != Game.Actor.get())
	{
		Engine->SetGameActor(Game.Actor.get());
		// Thrown out of the inventory: in front of the actor, a little off the ground (it falls from there).
		Engine->GameUi().onDropItem = [](const noolith::game::Item& Item)
		{
			FPersistentGame& G = GameStore();
			if (!G.Actor)
			{
				return;
			}
			const float H = G.Actor->heading;
			const float At[3] = {G.Actor->position[0] + std::sin(H) * 0.7f, G.Actor->position[1] + 1.0f, G.Actor->position[2] + std::cos(H) * 0.7f};
			G.Dropped.push_back(G.World.AddDropped(Item, At));
		};
		Engine->GameUi().onUse = [] { GameStore().bUseRequested = true; };
	}
	return Game.Actor.get();
}

bool FNoolithScriptEngine::HasActor() const
{
	return NoolithScriptEngineDetail::PersistentGame(DataDir).Actor != nullptr;
}

void FNoolithScriptEngine::NewGameActor()
{
	using namespace NoolithScriptEngineDetail;
	FPersistentGame& Game = PersistentGame(DataDir);
	MakeNewActor(Game);
	Game.Dropped.clear();
	Game.World.Clear();
	Game.PickupCandidate = 0;
	if (Engine)
	{
		Engine->SetGameActor(nullptr);
	}
	NoolithActor(DataDir, Engine.Get());
}

bool FNoolithScriptEngine::SetActorJson(const FString& Json)
{
	using namespace NoolithScriptEngineDetail;
	FPersistentGame& Game = PersistentGame(DataDir);
	MakeNewActor(Game); // the profile and the condition's rates; the saved parts over them
	const bool bRead = Game.Actor->FromJson(ToStd(Json), *Game.Catalogue);
	Game.Dropped.clear();
	if (Engine)
	{
		Engine->SetGameActor(nullptr);
	}
	NoolithActor(DataDir, Engine.Get());
	return bRead;
}

FString FNoolithScriptEngine::GetActorJson() const
{
	const auto& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	return Game.Actor ? NoolithScriptEngineDetail::ToF(Game.Actor->ToJson()) : FString();
}

void FNoolithScriptEngine::UpdateActor(float DeltaSeconds, const FVector& Position, float YawDegrees, const FNoolithActorMotion& Motion)
{
	noolith::game::Actor* Actor = NoolithActor(DataDir, Engine.Get());
	if (!Actor)
	{
		return;
	}
	ToXray(Position, Actor->position);
	const FVector Forward = FRotator(0.0f, YawDegrees, 0.0f).Vector();
	float Dir[3];
	ToXray(Forward, Dir, 1.0f);
	Actor->heading = FMath::Atan2(Dir[0], Dir[2]);
	if (Engine)
	{
		Actor->level = Engine->LevelName();
	}
	noolith::game::Motion M;
	M.moving = Motion.bMoving;
	M.accelerated = Motion.bRunning || Motion.bSprinting;
	M.sprinting = Motion.bSprinting;
	M.jumped = Motion.bJumped;
	NoolithScriptEngineDetail::FPersistentGame& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	Actor->Update(DeltaSeconds * Game.TimeFactor, DeltaSeconds, M);
	// (The weapon and the hands follow in UpdateWeapon.)
	if (Engine && Engine->HasGameUi())
	{
		// "You're too tired / overloaded to move" on the HUD.
		Engine->GameUi().ShowMoveAttempt(Motion.bMoving);
	}
	Game.bLastMoving = Motion.bMoving;
	Game.bLastSprinting = Motion.bSprinting;
}

FNoolithPostProcess FNoolithScriptEngine::UpdatePostEffectors(float DeltaSeconds)
{
	FNoolithPostProcess Out;
	if (!Engine)
	{
		return Out;
	}
	const noolith::game::PostProcessInfo& Info = Engine->UpdatePostEffectors(DeltaSeconds);
	Out.bActive = !Info.IsIdentity();
	Out.Base = FLinearColor(Info.colorBase[0], Info.colorBase[1], Info.colorBase[2]);
	Out.GrayColor = FLinearColor(Info.colorGray[0], Info.colorGray[1], Info.colorGray[2]);
	Out.Add = FLinearColor(Info.colorAdd[0], Info.colorAdd[1], Info.colorAdd[2]);
	Out.Gray = Info.gray;
	Out.Blur = Info.blur;
	Out.DualityH = Info.dualityH;
	Out.DualityV = Info.dualityV;
	Out.NoiseIntensity = Info.noiseIntensity;
	Out.NoiseGrain = Info.noiseGrain;
	Out.NoiseFps = Info.noiseFps;
	return Out;
}

FNoolithWeaponFrame FNoolithScriptEngine::UpdateWeapon(float DeltaSeconds, const FVector& Eye, const FVector& Direction, const FNoolithShooterState& State)
{
	using namespace noolith::game;
	FNoolithWeaponFrame Out;
	noolith::game::Actor* Actor = NoolithActor(DataDir, Engine.Get());
	if (!Actor)
	{
		return Out;
	}
	NoolithScriptEngineDetail::FPersistentGame& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	// g_game_difficulty (the options): the actor's immunities and its weapons' hit power.
	if (Engine)
	{
		const Difficulty D = static_cast<Difficulty>(FMath::Clamp(Engine->GameDifficulty(), 0, 3));
		if (D != Game.Difficulty || Actor->GetDifficulty() != D)
		{
			Game.Difficulty = D;
			Actor->SetDifficulty(D);
		}
	}
	float EyeX[3], DirX[3];
	ToXray(Eye, EyeX);
	ToXray(Direction.GetSafeNormal(), DirX, 1.0f);
	ShooterState S;
	S.velocity = State.Velocity * 0.01f;
	S.angularVelocity = FMath::DegreesToRadians(State.AngularVelocity);
	S.crouch = State.bCrouch;
	S.accelerated = State.bAccelerated;
	S.aiming = Actor->weapon.Zoomed();
	Game.WeaponTime += DeltaSeconds;
	const bool bReady = !Game.Hud || Game.Hud->Ready();
	const Weapon::Frame F = Actor->UpdateWeapon(DeltaSeconds, EyeX, DirX, S, bReady, Game.WeaponTime);
	const WeaponParams* P = Actor->weapon.Params();
	auto AddSound = [&](const char* Name, int Count = 1) {
		const WeaponSound* Snd = P ? P->Sound(Name) : nullptr;
		for (int32 I = 0; Snd && I < Count; ++I)
		{
			Out.Sounds.Add({NoolithScriptEngineDetail::ToF(Snd->file), Snd->volume, Snd->delay});
		}
		return Snd != nullptr;
	};
	if (F.shotCount > 0 && !(P && P->knife))
	{
		AddSound("snd_shoot", F.shotCount);
	}
	if (F.swing)
	{
		AddSound("snd_shoot");
	}
	if (F.emptyClick || F.misfire)
	{
		AddSound("snd_empty");
	}
	if (Engine && Engine->HasGameUi())
	{
		// "Your weapon has jammed" on the HUD.
		Engine->GameUi().ShowWeaponFrame(F.misfire, F.emptyClick);
	}
	if (Game.Hud)
	{
		Game.Hud->Follow(*Actor, F);
		Game.Hud->Update(DeltaSeconds, Game.bLastMoving, Game.bLastSprinting);
		// The hands' changes of state sound as the weapon's (snd_draw, snd_holster, snd_reload).
		const int HudState = static_cast<int>(Game.Hud->GetState());
		if (HudState != Game.LastHudState && Game.Hud->Current())
		{
			const WeaponParams* Shown = Actor->ActiveItem() && Game.Catalogue && Game.Catalogue->GetIni()
				? WeaponParams::Get(*Game.Catalogue->GetIni(), Actor->ActiveItem()->section) : nullptr;
			const WeaponParams* Was = P;
			P = Shown ? Shown : P;
			switch (static_cast<PlayerHud::State>(HudState))
			{
			case PlayerHud::State::Showing: AddSound("snd_draw"); break;
			case PlayerHud::State::Hiding: AddSound("snd_holster"); break;
			case PlayerHud::State::Reloading:
				if (!(Actor->ActiveItem() && Actor->ActiveItem()->ammo == 0 && AddSound("snd_reload_empty")))
				{
					AddSound("snd_reload");
				}
				break;
			default: break;
			}
			P = Was;
		}
		Game.LastHudState = HudState;
	}
	Out.Shots.Append(F.shots.data(), static_cast<int32>(F.shots.size()));
	if (P && F.shotCount > 0 && !P->knife)
	{
		Out.bShot = true;
		Out.FlameParticles = NoolithScriptEngineDetail::ToF(P->flameParticles);
		Out.SmokeParticles = NoolithScriptEngineDetail::ToF(P->smokeParticles);
		Out.ShellParticles = NoolithScriptEngineDetail::ToF(P->shellParticles);
		Out.bLight = P->lightEnabled;
		Out.LightColor = FLinearColor(P->lightColor[0], P->lightColor[1], P->lightColor[2]);
		Out.LightRange = P->lightRange;
		Out.LightTime = P->lightTime;
	}
	// The recoil this frame: X-Ray turns the view up by the climb (CWeaponShotEffector::ChangeHP).
	Out.RecoilPitch = FMath::RadiansToDegrees(Actor->weapon.Recoil().DeltaPitch());
	Out.RecoilYaw = FMath::RadiansToDegrees(Actor->weapon.Recoil().DeltaYaw());
	Out.bZoomed = Actor->weapon.Zoomed();
	const noolith::game::Item* Aimed = Actor->ActiveItem();
	Out.ZoomFov = P && Out.bZoomed ? P->ZoomFov(Aimed ? Aimed->addons : static_cast<uint8_t>(0)) : 0.0f;
	// The scope's picture is over the screen: the hands and the weapon aren't drawn (CWeapon::need_renderable).
	Out.bScopeShown = Engine && Engine->HasGameUi() && Engine->GameUi().IsScopeShown();
	// The crosshair spreads by the view's field of view.
	FNoolithScriptView View;
	if (Engine && Engine->HasUiContext() && Camera && Camera(View))
	{
		Engine->UiContext().viewFov = View.Fov;
	}
	return Out;
}

void FNoolithScriptEngine::ReleaseWeapon()
{
	if (Engine && Engine->GameActor())
	{
		Engine->GameUi().ReleaseWeapon();
	}
}

FNoolithActorStatus FNoolithScriptEngine::HitActor(const noolith::game::Hit& Hit)
{
	if (noolith::game::Actor* Actor = NoolithActor(DataDir, Engine.Get()))
	{
		Actor->TakeHit(Hit);
	}
	return GetActorStatus();
}

float FNoolithScriptEngine::GetActorHitProbability() const
{
	const auto& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	return Game.Actor ? Game.Actor->HitProbability() : 1.0f;
}

const noolith::game::BallisticsConfig& FNoolithScriptEngine::GetBallistics() const
{
	return NoolithScriptEngineDetail::PersistentGame(DataDir).Ballistics;
}

const noolith::Ini* FNoolithScriptEngine::GetSystemIni() const
{
	return NoolithScriptEngineDetail::PersistentGame(DataDir).SystemIni.get();
}

void FNoolithScriptEngine::SetDifficulty(noolith::game::Difficulty Difficulty)
{
	auto& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	Game.Difficulty = Difficulty;
	if (Game.Actor)
	{
		Game.Actor->SetDifficulty(Difficulty);
	}
}

noolith::game::PlayerHud* FNoolithScriptEngine::GetPlayerHud() const
{
	NoolithActor(DataDir, Engine.Get());
	return NoolithScriptEngineDetail::PersistentGame(DataDir).Hud.get();
}

bool FNoolithScriptEngine::IsWeaponShown() const
{
	return !Engine || (Engine->WeaponShown() && !Engine->WeaponBlocked());
}

FNoolithActorStatus FNoolithScriptEngine::GetActorStatus() const
{
	FNoolithActorStatus Status;
	const auto& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	if (const noolith::game::Actor* Actor = Game.Actor.get())
	{
		const noolith::game::ActorCondition& C = Actor->condition;
		Status.Health = C.health;
		Status.Power = C.power;
		Status.Radiation = C.radiation;
		Status.Weight = Actor->inventory.TotalWeight();
		Status.MaxWeight = Actor->MaxCarryWeight();
		// CActor::CanWalk: out of breath, or more than half again too heavy.
		Status.bCantWalk = C.IsCantWalk() || Status.Weight > Status.MaxWeight + 10.0f;
		Status.bCantSprint = C.IsCantSprint() || Status.Weight > Status.MaxWeight;
		Status.bDead = C.IsDead();
	}
	return Status;
}

void FNoolithScriptEngine::SetGameUiActive(bool bActive)
{
	if (!Engine)
	{
		return;
	}
	if (bActive)
	{
		NoolithActor(DataDir, Engine.Get());
	}
	else if (Engine->HasGameUi())
	{
		CloseGameDialogs();
	}
	Engine->SetGameUiActive(bActive);
}

bool FNoolithScriptEngine::IsGameUiActive() const
{
	return Engine && Engine->IsGameUiActive();
}

bool FNoolithScriptEngine::GameUiKey(int32 Dik, bool bDown)
{
	if (!Engine || !Engine->IsGameUiActive() || Engine->IsMainMenuActive())
	{
		return false;
	}
	NoolithActor(DataDir, Engine.Get());
	return Engine->GameUi().OnGameKey(Dik, bDown);
}

bool FNoolithScriptEngine::IsGameDialogOpen() const
{
	return Engine && Engine->IsGameUiActive() && Engine->HasGameUi() && Engine->GameUi().AnyDialog();
}

void FNoolithScriptEngine::CloseGameDialogs()
{
	if (Engine && Engine->HasGameUi())
	{
		Engine->GameUi().ShowInventory(false);
		Engine->GameUi().ShowPda(false);
	}
}

TArray<uint32> FNoolithScriptEngine::TakeDroppedItems()
{
	TArray<uint32> Out;
	for (const uint32_t Id : NoolithScriptEngineDetail::PersistentGameDropped())
	{
		Out.Add(Id);
	}
	NoolithScriptEngineDetail::PersistentGameDropped().clear();
	return Out;
}

noolith::game::World& FNoolithScriptEngine::GetGameWorld() const
{
	return NoolithScriptEngineDetail::PersistentGame(DataDir).World;
}

void FNoolithScriptEngine::SetWorldLevel(const FString& Level)
{
	auto& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	Game.World.SetLevel(NoolithScriptEngineDetail::ToStd(Level.ToLower()));
	Game.Dropped.clear();
	Game.PickupCandidate = 0;
}

uint32 FNoolithScriptEngine::UpdatePickup(const FVector& Feet, const FVector& Eye, const FVector& Direction, TFunctionRef<bool(uint32 Id)> Visible)
{
	auto& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	float A[3], E[3], D[3];
	ToXray(Feet, A);
	ToXray(Eye, E);
	ToXray(Direction.GetSafeNormal(), D, 1.0f);
	const bool bAlive = Game.Actor && !Game.Actor->condition.IsDead();
	Game.PickupCandidate = bAlive ? Game.World.PickupCandidate(A, E, D, [&](const noolith::game::WorldItem& W) { return Visible(W.id); }) : 0;
	// The HUD's pick-up icon.
	if (Engine && Engine->GameActor())
	{
		if (noolith::ui::Hud* Hud = Engine->GameUi().GetHud())
		{
			const noolith::game::WorldItem* W = Game.World.Find(Game.PickupCandidate);
			Hud->SetPickupItem(W && Game.Catalogue ? Game.Catalogue->Get(W->section) : nullptr);
		}
	}
	return Game.PickupCandidate;
}

bool FNoolithScriptEngine::PeekUseRequest() const
{
	return NoolithScriptEngineDetail::PersistentGame(DataDir).bUseRequested;
}

bool FNoolithScriptEngine::TryTalk(uint16 Id)
{
	return Engine && Engine->StartTalk(Id);
}

bool FNoolithScriptEngine::TrySearch(uint16 Id)
{
	return Engine && Engine->StartSearch(Id);
}

void FNoolithScriptEngine::ShowUseTip(uint16 LookedAt)
{
	if (!Engine || !Engine->HasGameUi())
	{
		return;
	}
	noolith::ui::Hud* Hud = Engine->GameUi().GetHud();
	if (!Hud)
	{
		return;
	}
	std::string Tip = LookedAt != 0xFFFF ? Engine->UseTipOf(LookedAt) : std::string();
	if (Tip.empty() && NoolithScriptEngineDetail::PersistentGame(DataDir).PickupCandidate != 0)
	{
		Tip = "inventory_item_use";
	}
	Hud->SetUseTip(Tip);
}

bool FNoolithScriptEngine::IsTalking() const
{
	return Engine && Engine->Talk().Active();
}

bool FNoolithScriptEngine::TakeUseRequest()
{
	auto& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	const bool bUse = Game.bUseRequested;
	Game.bUseRequested = false;
	return bUse;
}

bool FNoolithScriptEngine::PickUp(uint32 Id)
{
	auto& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	noolith::game::Actor* Actor = NoolithActor(DataDir, Engine.Get());
	const noolith::game::WorldItem* W = Game.World.Find(Id);
	if (!Actor || !W || !Actor->TakeWorldItem(*W))
	{
		return false;
	}
	Game.World.Take(Id);
	if (Game.PickupCandidate == Id)
	{
		Game.PickupCandidate = 0;
	}
	return true;
}

FString FNoolithScriptEngine::GetWorldJson() const
{
	return NoolithScriptEngineDetail::ToF(NoolithScriptEngineDetail::PersistentGame(DataDir).World.ToJson());
}

bool FNoolithScriptEngine::SetWorldJson(const FString& Json)
{
	auto& Game = NoolithScriptEngineDetail::PersistentGame(DataDir);
	Game.Dropped.clear();
	Game.PickupCandidate = 0;
	if (Json.IsEmpty())
	{
		Game.World.Clear();
		return true;
	}
	return Game.World.FromJson(NoolithScriptEngineDetail::ToStd(Json));
}

/** The game's dialogs while a level is played and the main menu isn't up. */
static noolith::ui::GameUi* NoolithGameDialogs(noolith::script::Engine* Engine)
{
	return Engine && !Engine->IsMainMenuActive() && Engine->IsGameUiActive() && Engine->GameActor() ? &Engine->GameUi() : nullptr;
}

bool FNoolithScriptEngine::UiMouseMove(float X, float Y)
{
	if (Engine && Engine->IsMainMenuActive())
	{
		return Engine->MainMenu().OnMouseMove(X, Y);
	}
	noolith::ui::GameUi* Game = NoolithGameDialogs(Engine.Get());
	return Game && Game->AnyDialog() && Game->OnMouseMove(X, Y);
}

bool FNoolithScriptEngine::UiMouseButton(int32 Button, bool bDown)
{
	if (Engine && Engine->IsMainMenuActive())
	{
		return Engine->MainMenu().OnMouseButton(Button, bDown);
	}
	noolith::ui::GameUi* Game = NoolithGameDialogs(Engine.Get());
	return Game && Game->AnyDialog() && Game->OnMouseButton(Button, bDown);
}

bool FNoolithScriptEngine::UiMouseWheel(float Delta)
{
	if (Engine && Engine->IsMainMenuActive())
	{
		return Engine->MainMenu().OnMouseWheel(Delta);
	}
	noolith::ui::GameUi* Game = NoolithGameDialogs(Engine.Get());
	return Game && Game->AnyDialog() && Game->OnMouseWheel(Delta);
}

bool FNoolithScriptEngine::UiKey(int32 Dik, bool bDown)
{
	// A sequence playing (a film, slides, tips) sees the key first.
	if (bDown && Engine && Engine->TutorialKey(Dik))
	{
		return true;
	}
	if (Engine && Engine->IsMainMenuActive())
	{
		return Engine->MainMenu().OnKey(Dik, bDown);
	}
	noolith::ui::GameUi* Game = NoolithGameDialogs(Engine.Get());
	return Game && Game->OnGameKey(Dik, bDown);
}

bool FNoolithScriptEngine::UiKeyHold(int32 Dik)
{
	if (Engine && Engine->IsMainMenuActive())
	{
		return Engine->MainMenu().OnKeyHold(Dik);
	}
	noolith::ui::GameUi* Game = NoolithGameDialogs(Engine.Get());
	return Game && Game->AnyDialog() && Game->OnKeyHold(Dik);
}

bool FNoolithScriptEngine::UiTextInput(const FString& Text)
{
	if (Engine && Engine->IsMainMenuActive())
	{
		return Engine->MainMenu().OnTextInput(NoolithScriptEngineDetail::ToStd(Text));
	}
	noolith::ui::GameUi* Game = NoolithGameDialogs(Engine.Get());
	return Game && Game->AnyDialog() && Game->OnTextInput(NoolithScriptEngineDetail::ToStd(Text));
}

FString FNoolithScriptEngine::GetSavesDir() const
{
	FString Dir = DataDir;
	while (Dir.EndsWith(TEXT("/")) || Dir.EndsWith(TEXT("\\")))
	{
		Dir.LeftChopInline(1);
	}
	FString Game = FPaths::GetCleanFilename(Dir);
	if (Game.IsEmpty())
	{
		Game = TEXT("game");
	}
	return FPaths::ConvertRelativePathToFull(FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Noolith"), TEXT("Saves"), Game));
}

uint64 FNoolithScriptEngine::GetGameTime() const
{
	return Host ? static_cast<uint64>(Host->GameTime()) : 0;
}

int32 FNoolithScriptEngine::DikFromKeyName(const FString& Name)
{
	return noolith::ui::KeyCodeFromName(NoolithScriptEngineDetail::ToStd(Name));
}

void FNoolithScriptEngine::SetLevelName(const FString& Level)
{
	if (Engine)
	{
		Engine->SetLevelName(NoolithScriptEngineDetail::ToStd(Level.ToLower()));
	}
}

FNoolithScriptObject* FNoolithScriptEngine::SpawnObject(uint16 Id, const FString& Name, const FString& Section, const FVector& Position, const FVector& Direction)
{
	if (!Engine || !Engine->IsValid())
	{
		return nullptr;
	}
	noolith::script::ObjectSpawn Spawn;
	Spawn.id = Id;
	Spawn.name = NoolithScriptEngineDetail::ToStd(Name);
	Spawn.section = NoolithScriptEngineDetail::ToStd(Section);
	ToXray(Position, Spawn.position);
	ToXray(Direction, Spawn.direction, 1.0f);
	return Engine->SpawnObject(Spawn);
}

void FNoolithScriptEngine::Advance(float DeltaSeconds)
{
	Host->Advance(DeltaSeconds);
}

void FNoolithScriptEngine::UpdateObject(FNoolithScriptObject* Object, const FVector& Position, const FVector& Direction)
{
	if (!Engine || !Object)
	{
		return;
	}
	float P[3], D[3];
	ToXray(Position, P);
	ToXray(Direction, D, 1.0f);
	Engine->UpdateObject(Object, Host->GetDeltaMs(), P, D);
}

void FNoolithScriptEngine::DestroyObject(FNoolithScriptObject* Object)
{
	if (Engine && Object)
	{
		Engine->DestroyObject(Object);
	}
}

bool FNoolithScriptEngine::IsObjectRunning(const FNoolithScriptObject* Object) const
{
	return Engine && Engine->ObjectRunning(Object);
}
