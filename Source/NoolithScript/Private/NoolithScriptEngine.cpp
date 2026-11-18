#include "NoolithScriptEngine.h"
#include "NoolithText.h"

#include "CoreGlobals.h"
#include "Math/RotationMatrix.h"
#include "Misc/OutputDeviceRedirector.h"
#include "Misc/Paths.h"

#include <string>

DEFINE_LOG_CATEGORY(LogNoolithScript);

namespace NoolithScriptEngineDetail
{
	/** Text for the core: UTF-8 bytes, kept while the call that takes them runs. */
	struct FUtf8Text
	{
		explicit FUtf8Text(const FString& Text)
		{
			const FTCHARToUTF8 Utf8(*Text);
			Bytes.assign(Utf8.Get(), static_cast<size_t>(Utf8.Length()));
		}
		NoolithStr Str() const { return NoolithStr{Bytes.data(), Bytes.size()}; }
		std::string Bytes;
	};

	bool IsUtf8(const char* Data, size_t Size)
	{
		for (size_t i = 0; i < Size;)
		{
			const uint8 C = static_cast<uint8>(Data[i]);
			const int32 Extra = C < 0x80 ? 0 : (C & 0xE0) == 0xC0 ? 1 : (C & 0xF0) == 0xE0 ? 2 : (C & 0xF8) == 0xF0 ? 3 : -1;
			if (Extra < 0 || i + static_cast<size_t>(Extra) >= Size)
			{
				return false;
			}
			for (int32 k = 1; k <= Extra; ++k)
			{
				if ((static_cast<uint8>(Data[i + static_cast<size_t>(k)]) & 0xC0) != 0x80)
				{
					return false;
				}
			}
			i += static_cast<size_t>(Extra) + 1;
		}
		return true;
	}

	FString ToF(NoolithStr Text)
	{
		return NoolithToString(Text);
	}

	/** The last failure of the core, as text. */
	FString LastError()
	{
		return ToF(noolith_last_error());
	}

	/** A list of text from the core, gathered. */
	void AddText(void* User, NoolithStr Text)
	{
		static_cast<TArray<FString>*>(User)->Add(ToF(Text));
	}

	FString ScriptSavesDir(const FString& DataDir)
	{
		FString Dir = DataDir;
		while (Dir.EndsWith(TEXT("/")) || Dir.EndsWith(TEXT("\\")))
		{
			Dir.LeftChopInline(1);
		}
		FString Name = FPaths::GetCleanFilename(Dir);
		if (Name.IsEmpty())
		{
			Name = TEXT("game");
		}
		return FPaths::ConvertRelativePathToFull(FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Noolith"), TEXT("Saves"), Name));
	}

	/**
	 * The player of the game being played, kept outside the script engine (which starts over with
	 * every level built): the actor, the item catalogue, the hands, the levels' items.
	 */
	struct FPersistentGame
	{
		FString DataDir;
		NoolithGame* Game = nullptr;
	};

	FPersistentGame& GameStore()
	{
		static FPersistentGame Store;
		return Store;
	}
}

FString NoolithToString(NoolithStr Text)
{
	if (Text.data == nullptr || Text.size == 0)
	{
		return FString();
	}
	if (NoolithScriptEngineDetail::IsUtf8(Text.data, Text.size))
	{
		const FUTF8ToTCHAR Converted(Text.data, static_cast<int32>(Text.size));
		return FString(Converted.Length(), Converted.Get());
	}
	static const uint16 High[64] = {
		0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021, 0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F,
		0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x003F, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F,
		0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7, 0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
		0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7, 0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457};
	FString Out;
	Out.Reserve(static_cast<int32>(Text.size));
	for (size_t i = 0; i < Text.size; ++i)
	{
		const uint8 C = static_cast<uint8>(Text.data[i]);
		Out.AppendChar(static_cast<TCHAR>(C < 0x80 ? C : C >= 0xC0 ? 0x0410 + (C - 0xC0) : High[C - 0x80]));
	}
	return Out;
}

/** What the engine asks of Unreal: the host table's functions, each with the engine as its user. */
struct FNoolithScriptHostCalls
{
	static FNoolithScriptEngine& Owner(void* User) { return *static_cast<FNoolithScriptEngine*>(User); }

	static void Log(void* User, int32_t Level, NoolithStr Text)
	{
		const FString Line = NoolithScriptEngineDetail::ToF(Text);
		switch (Level)
		{
		case NOOLITH_LOG_ERROR:
			UE_LOG(LogNoolithScript, Error, TEXT("%s"), *Line);
			// A Lua panic ends the process right after its log line: make sure the line is written.
			GLog->Flush();
			break;
		case NOOLITH_LOG_WARNING: UE_LOG(LogNoolithScript, Warning, TEXT("%s"), *Line); break;
		case NOOLITH_LOG_DETAIL: UE_LOG(LogNoolithScript, Verbose, TEXT("%s"), *Line); break;
		default:
			if (Owner(User).PrintHandler)
			{
				Owner(User).PrintHandler(Line);
			}
			else
			{
				UE_LOG(LogNoolithScript, Log, TEXT("%s"), *Line);
			}
			break;
		}
	}

	static float TimeOfDay(void* User)
	{
		const FNoolithScriptEngine& Engine = Owner(User);
		return FMath::Max(0.0f, Engine.TimeOfDay ? Engine.TimeOfDay() : 9.0f * 3600.0f);
	}

	static bool Camera(void* User, NoolithCamera* Out)
	{
		FNoolithScriptView View;
		if (!Owner(User).Camera || !Owner(User).Camera(View))
		{
			return false;
		}
		const FRotationMatrix Axes(View.Rotation);
		FNoolithScriptEngine::ToXray(View.Position, Out->position);
		FNoolithScriptEngine::ToXray(Axes.GetUnitAxis(EAxis::X), Out->direction, 1.0f);
		FNoolithScriptEngine::ToXray(Axes.GetUnitAxis(EAxis::Z), Out->top, 1.0f);
		FNoolithScriptEngine::ToXray(Axes.GetUnitAxis(EAxis::Y), Out->right, 1.0f);
		Out->width = View.ViewportSize.X > 0 ? static_cast<uint32_t>(View.ViewportSize.X) : 1920u;
		Out->height = View.ViewportSize.Y > 0 ? static_cast<uint32_t>(View.ViewportSize.Y) : 1080u;
		// X-Ray's fFOV is the vertical angle (its projection's height scale is cot(fFOV / 2)).
		const float HalfHorizontal = FMath::DegreesToRadians(FMath::Clamp(View.Fov, 1.0f, 179.0f) * 0.5f);
		Out->fov = FMath::RadiansToDegrees(2.0f * FMath::Atan(FMath::Tan(HalfHorizontal) * static_cast<float>(Out->height) / static_cast<float>(Out->width)));
		return true;
	}

	static bool ExecuteConsole(void* User, NoolithStr Command)
	{
		const FNoolithScriptEngine& Engine = Owner(User);
		return Engine.ConsoleHandler && Engine.ConsoleHandler(NoolithScriptEngineDetail::ToF(Command));
	}

	static bool SavesDir(void* User, NoolithBuffer* Out)
	{
		const NoolithScriptEngineDetail::FUtf8Text Dir(Owner(User).GetSavesDir());
		noolith_buffer_set(Out, Dir.Str());
		return true;
	}

	static void PlayUiSound(void* User, NoolithStr Sound)
	{
		if (Owner(User).UiSoundHandler)
		{
			Owner(User).UiSoundHandler(NoolithScriptEngineDetail::ToF(Sound));
		}
	}

	static bool TextureSize(void* User, NoolithStr Texture, float* Width, float* Height)
	{
		*Width = *Height = 0.0f;
		const FNoolithScriptEngine& Engine = Owner(User);
		return Engine.UiTextureSize && Engine.UiTextureSize(NoolithScriptEngineDetail::ToF(Texture), *Width, *Height);
	}

	static bool SetWeather(void* User, NoolithStr Name, bool bNow)
	{
		const FNoolithScriptEngine& Engine = Owner(User);
		return Engine.WeatherHandler && Engine.WeatherHandler(NoolithScriptEngineDetail::ToF(Name), bNow);
	}

	static bool WeatherName(void* User, NoolithBuffer* Out)
	{
		const FNoolithScriptEngine& Engine = Owner(User);
		if (!Engine.WeatherNameGetter)
		{
			return false;
		}
		const NoolithScriptEngineDetail::FUtf8Text Name(Engine.WeatherNameGetter());
		noolith_buffer_set(Out, Name.Str());
		return true;
	}

	static void SetInputEnabled(void* User, bool bEnabled)
	{
		if (Owner(User).InputHandler)
		{
			Owner(User).InputHandler(bEnabled);
		}
	}

	static void PostProcessEffector(void* User, int32_t Id, NoolithStr File, bool bCyclic)
	{
		if (Owner(User).PostEffectHandler)
		{
			Owner(User).PostEffectHandler(Id, NoolithScriptEngineDetail::ToF(File), bCyclic);
		}
	}

	// sound_object and particles_object, through the game's effects.
	static FNoolithScriptSound ToSound(const NoolithSound& Play)
	{
		FNoolithScriptSound Sound;
		Sound.Name = NoolithScriptEngineDetail::ToF(Play.name);
		for (size_t i = 0; i < Play.tail_count; ++i)
		{
			Sound.Tails.Add(NoolithScriptEngineDetail::ToF(Play.tails[i]));
		}
		Sound.bPositioned = Play.positioned;
		Sound.Position = FNoolithScriptEngine::FromXray(Play.position);
		Sound.bLooped = Play.looped;
		Sound.Delay = Play.delay;
		Sound.Volume = Play.volume;
		Sound.Frequency = Play.frequency;
		Sound.MinDistance = Play.min_distance;
		Sound.MaxDistance = Play.max_distance;
		return Sound;
	}

	static uint32_t StartSound(void* User, const NoolithSound* Sound)
	{
		const FNoolithScriptEngine& Engine = Owner(User);
		return Engine.Effects ? Engine.Effects->StartSound(ToSound(*Sound)) : 0u;
	}

	static void UpdateSound(void* User, uint32_t Handle, const NoolithSound* Sound)
	{
		if (Owner(User).Effects)
		{
			Owner(User).Effects->UpdateSound(Handle, ToSound(*Sound));
		}
	}

	static void StopSound(void* User, uint32_t Handle, bool bDeferred)
	{
		if (Owner(User).Effects)
		{
			Owner(User).Effects->StopSound(Handle, bDeferred);
		}
	}

	static bool SoundPlaying(void* User, uint32_t Handle)
	{
		return Owner(User).Effects && Owner(User).Effects->IsSoundPlaying(Handle);
	}

	static uint32_t SoundLength(void* User, NoolithStr Name)
	{
		const FNoolithScriptEngine& Engine = Owner(User);
		return Engine.Effects ? Engine.Effects->GetSoundLengthMs(NoolithScriptEngineDetail::ToF(Name)) : 0u;
	}

	static uint32_t StartParticles(void* User, NoolithStr Name, const float Position[3])
	{
		const FNoolithScriptEngine& Engine = Owner(User);
		return Engine.Effects ? Engine.Effects->StartParticles(NoolithScriptEngineDetail::ToF(Name), FNoolithScriptEngine::FromXray(Position)) : 0u;
	}

	static void MoveParticles(void* User, uint32_t Handle, const float Position[3])
	{
		if (Owner(User).Effects)
		{
			Owner(User).Effects->MoveParticles(Handle, FNoolithScriptEngine::FromXray(Position));
		}
	}

	static void StopParticles(void* User, uint32_t Handle, bool bDeferred)
	{
		if (Owner(User).Effects)
		{
			Owner(User).Effects->StopParticles(Handle, bDeferred);
		}
	}

	static void RemoveParticles(void* User, uint32_t Handle)
	{
		if (Owner(User).Effects)
		{
			Owner(User).Effects->RemoveParticles(Handle);
		}
	}

	static bool ParticlesPlaying(void* User, uint32_t Handle)
	{
		return Owner(User).Effects && Owner(User).Effects->AreParticlesPlaying(Handle);
	}

	static bool ParticlesLooped(void* User, NoolithStr Name)
	{
		return Owner(User).Effects && Owner(User).Effects->AreParticlesLooped(NoolithScriptEngineDetail::ToF(Name));
	}

	/** The table, the engine as its user. The clock, the game time, the files and the films'
	 *  lengths are the core's own (null here). */
	static NoolithScriptHost Table(FNoolithScriptEngine& Engine)
	{
		NoolithScriptHost Host = {};
		Host.user = &Engine;
		Host.log = &Log;
		Host.time_of_day = &TimeOfDay;
		Host.camera = &Camera;
		Host.execute_console = &ExecuteConsole;
		Host.saves_dir = &SavesDir;
		Host.play_ui_sound = &PlayUiSound;
		Host.texture_size = &TextureSize;
		Host.set_weather = &SetWeather;
		Host.weather_name = &WeatherName;
		Host.set_input_enabled = &SetInputEnabled;
		Host.post_process_effector = &PostProcessEffector;
		Host.start_sound = &StartSound;
		Host.update_sound = &UpdateSound;
		Host.stop_sound = &StopSound;
		Host.sound_playing = &SoundPlaying;
		Host.sound_length = &SoundLength;
		Host.start_particles = &StartParticles;
		Host.move_particles = &MoveParticles;
		Host.stop_particles = &StopParticles;
		Host.remove_particles = &RemoveParticles;
		Host.particles_playing = &ParticlesPlaying;
		Host.particles_looped = &ParticlesLooped;
		return Host;
	}
};

FNoolithScriptEngine::FNoolithScriptEngine(const FString& GameDataDir)
	: DataDir(GameDataDir)
{
	const NoolithScriptHost Host = FNoolithScriptHostCalls::Table(*this);
	const NoolithScriptEngineDetail::FUtf8Text Dir(GameDataDir);
	Engine = noolith_engine_new(Dir.Str(), &Host, 0u);
	if (!Engine)
	{
		UE_LOG(LogNoolithScript, Error, TEXT("The script engine couldn't be made: %s"), *NoolithScriptEngineDetail::LastError());
	}
}

FNoolithScriptEngine::~FNoolithScriptEngine()
{
	// The scripts' net_destroy runs while the engine goes: the host's functions are still called.
	noolith_engine_free(Engine);
	Engine = nullptr;
	noolith_ini_free(SystemIni);
	SystemIni = nullptr;
}

NoolithGame* FNoolithScriptEngine::Game() const
{
	using namespace NoolithScriptEngineDetail;
	FPersistentGame& Store = GameStore();
	FString Dir = DataDir;
	while (Dir.EndsWith(TEXT("/")) || Dir.EndsWith(TEXT("\\")))
	{
		Dir.LeftChopInline(1);
	}
	if (!Store.Game || Store.DataDir != Dir)
	{
		noolith_game_free(Store.Game);
		const FUtf8Text Text(Dir);
		Store.Game = noolith_game_open(Text.Str());
		Store.DataDir = Dir;
		if (!Store.Game)
		{
			UE_LOG(LogNoolithScript, Error, TEXT("The player's game couldn't be made for %s: %s"), *Dir, *LastError());
		}
	}
	return Store.Game;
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

bool FNoolithScriptEngine::Start()
{
	return Engine && noolith_engine_start(Engine);
}

bool FNoolithScriptEngine::IsStarted() const
{
	return Engine && noolith_engine_is_started(Engine);
}

bool FNoolithScriptEngine::StartGame(FString& OutError)
{
	if (!Engine)
	{
		OutError = TEXT("no script engine");
		return false;
	}
	bGameStarted = true;
	const bool bOk = noolith_engine_start_game(Engine);
	OutError = bOk ? FString() : NoolithScriptEngineDetail::LastError();
	if (bOk)
	{
		// CGamePersistent::start_game_intro: a new game opens with the game's intro.
		noolith_engine_start_tutorial(Engine, noolith_str("intro_game"));
	}
	return bOk;
}

void FNoolithScriptEngine::StartProfile(int32 IntervalMs)
{
	if (Engine)
	{
		noolith_engine_start_profile(Engine, IntervalMs);
	}
}

bool FNoolithScriptEngine::IsProfiling() const
{
	return Engine && noolith_engine_is_profiling(Engine);
}

void FNoolithScriptEngine::DropProfileGap()
{
	if (IsProfiling())
	{
		noolith_engine_drop_profile_gap(Engine);
	}
}

int32 FNoolithScriptEngine::StopProfile(FString& OutSummary, FString& OutFolded)
{
	if (!IsProfiling())
	{
		return 0;
	}
	NoolithStr Summary = {nullptr, 0};
	NoolithStr Folded = {nullptr, 0};
	const int32 Samples = noolith_engine_stop_profile(Engine, 25, &Summary, &Folded);
	OutSummary = NoolithScriptEngineDetail::ToF(Summary);
	OutFolded = NoolithScriptEngineDetail::ToF(Folded);
	return Samples;
}

bool FNoolithScriptEngine::HasALife() const
{
	return Engine && noolith_engine_has_alife(Engine);
}

void FNoolithScriptEngine::UpdateALife()
{
	if (Engine)
	{
		noolith_engine_update_alife(Engine, DeltaMs);
	}
}

TArray<FNoolithALifeSwitch> FNoolithScriptEngine::TakeALifeSwitches()
{
	TArray<FNoolithALifeSwitch> Out;
	if (!Engine)
	{
		return Out;
	}
	noolith_engine_take_alife_switches(Engine, [](void* User, const NoolithALifeSwitch* S) {
		using namespace NoolithScriptEngineDetail;
		FNoolithALifeSwitch& Switch = static_cast<TArray<FNoolithALifeSwitch>*>(User)->AddDefaulted_GetRef();
		Switch.Id = S->id;
		Switch.bOnline = S->online;
		Switch.Name = ToF(S->name);
		Switch.Section = ToF(S->section);
		// The models are found by their path with backslashes, without the extension.
		Switch.Visual = ToF(S->visual).TrimStartAndEnd().Replace(TEXT("/"), TEXT("\\"));
		if (Switch.Visual.EndsWith(TEXT(".ogf"), ESearchCase::IgnoreCase))
		{
			Switch.Visual.LeftChopInline(4);
		}
		Switch.Position = FVector(S->position[2], S->position[0], S->position[1]) * 100.0;
		// X-Ray's heading turns the other way round from Unreal's yaw.
		Switch.Yaw = -FMath::RadiansToDegrees(S->heading);
		Switch.bAlive = S->alive;
		Switch.bStalker = S->stalker;
		Switch.Squad = S->squad;
		Switch.SquadIndex = S->squad_index;
	}, &Out);
	return Out;
}

TArray<FNoolithCreaturePose> FNoolithScriptEngine::GetCreaturePoses() const
{
	TArray<FNoolithCreaturePose> Out;
	if (!Engine)
	{
		return Out;
	}
	noolith_engine_each_creature_pose(Engine, [](void* User, const NoolithCreaturePose* P) {
		FNoolithCreaturePose& Pose = static_cast<TArray<FNoolithCreaturePose>*>(User)->AddDefaulted_GetRef();
		Pose.Id = P->id;
		Pose.Position = FVector(P->position[2], P->position[0], P->position[1]) * 100.0;
		Pose.Yaw = -FMath::RadiansToDegrees(P->heading);
		Pose.Movement = P->movement;
	}, &Out);
	return Out;
}

FString FNoolithScriptEngine::DescribeALife() const
{
	return Engine ? NoolithScriptEngineDetail::ToF(noolith_engine_describe_alife(Engine)) : FString(TEXT("no script engine"));
}

void FNoolithScriptEngine::ALifeObjectDied(uint16 Id, uint16 KillerId)
{
	if (Engine)
	{
		noolith_engine_alife_died(Engine, Id, KillerId);
	}
}

TArray<FString> FNoolithScriptEngine::GetScriptNames() const
{
	TArray<FString> Names;
	if (Engine)
	{
		noolith_engine_each_script_name(Engine, &NoolithScriptEngineDetail::AddText, &Names);
	}
	return Names;
}

bool FNoolithScriptEngine::CompileScript(const FString& Name, FString& OutError)
{
	const NoolithScriptEngineDetail::FUtf8Text Text(Name);
	const bool bOk = Engine && noolith_engine_compile_script(Engine, Text.Str());
	OutError = bOk ? FString() : Engine ? NoolithScriptEngineDetail::LastError() : FString(TEXT("no script engine"));
	return bOk;
}

bool FNoolithScriptEngine::RunScript(const FString& Name, FString& OutError)
{
	const NoolithScriptEngineDetail::FUtf8Text Text(Name);
	const bool bOk = Engine && noolith_engine_run_script(Engine, Text.Str());
	OutError = bOk ? FString() : Engine ? NoolithScriptEngineDetail::LastError() : FString(TEXT("no script engine"));
	return bOk;
}

bool FNoolithScriptEngine::RunString(const FString& Code, FString& OutError, TArray<FString>* OutResults)
{
	if (!Engine)
	{
		OutError = TEXT("no script engine");
		return false;
	}
	const NoolithScriptEngineDetail::FUtf8Text Text(Code);
	TArray<FString> Results;
	const bool bOk = noolith_engine_run_string(Engine, Text.Str(), &NoolithScriptEngineDetail::AddText, &Results);
	OutError = bOk ? FString() : NoolithScriptEngineDetail::LastError();
	if (OutResults)
	{
		OutResults->Append(Results);
	}
	return bOk;
}

bool FNoolithScriptEngine::CallFunction(const FString& Name, FString& OutError)
{
	const NoolithScriptEngineDetail::FUtf8Text Text(Name);
	const bool bOk = Engine && noolith_engine_call_function(Engine, Text.Str());
	OutError = bOk ? FString() : Engine ? NoolithScriptEngineDetail::LastError() : FString(TEXT("no script engine"));
	return bOk;
}

TArray<FString> FNoolithScriptEngine::GetMissingApi() const
{
	TArray<FString> Names;
	if (Engine)
	{
		noolith_engine_each_missing_api(Engine, &NoolithScriptEngineDetail::AddText, &Names);
	}
	return Names;
}

bool FNoolithScriptEngine::ShowMainMenu(bool bShow)
{
	return Engine && noolith_engine_show_main_menu(Engine, bShow);
}

bool FNoolithScriptEngine::IsMainMenuActive() const
{
	return Engine && noolith_engine_is_main_menu_active(Engine);
}

void FNoolithScriptEngine::ExecuteConsole(const FString& Command)
{
	if (Engine)
	{
		const NoolithScriptEngineDetail::FUtf8Text Text(Command);
		noolith_engine_execute_console(Engine, Text.Str());
	}
}

void FNoolithScriptEngine::UiFrame(uint32 TimeMs)
{
	if (Engine)
	{
		noolith_engine_ui_frame(Engine, TimeMs);
	}
}

TConstArrayView<NoolithDrawQuad> FNoolithScriptEngine::GetUiDrawList() const
{
	if (!Engine)
	{
		return TConstArrayView<NoolithDrawQuad>();
	}
	size_t Count = 0;
	const NoolithDrawQuad* Quads = noolith_engine_draw_list(Engine, &Count);
	return Quads ? TConstArrayView<NoolithDrawQuad>(Quads, static_cast<int32>(Count)) : TConstArrayView<NoolithDrawQuad>();
}

bool FNoolithScriptEngine::UiNeedsCursor() const
{
	return Engine && noolith_engine_ui_needs_cursor(Engine);
}

TArray<FString> FNoolithScriptEngine::GetMenuMusic(bool& bOutRandom) const
{
	TArray<FString> Tracks;
	bOutRandom = false;
	if (Engine)
	{
		noolith_engine_menu_music(Engine, &NoolithScriptEngineDetail::AddText, &Tracks, &bOutRandom);
	}
	return Tracks;
}

bool FNoolithScriptEngine::HasActor() const
{
	return Game() && noolith_game_has_actor(Game());
}

void FNoolithScriptEngine::NewGameActor()
{
	if (Game())
	{
		noolith_game_new_actor(Game(), Engine);
	}
}

bool FNoolithScriptEngine::SetActorJson(const FString& Json)
{
	const NoolithScriptEngineDetail::FUtf8Text Text(Json);
	return Game() && noolith_game_set_actor_json(Game(), Engine, Text.Str());
}

FString FNoolithScriptEngine::GetActorJson() const
{
	return Game() ? NoolithScriptEngineDetail::ToF(noolith_game_actor_json(Game())) : FString();
}

void FNoolithScriptEngine::UpdateActor(float DeltaSeconds, const FVector& Position, float YawDegrees, const FNoolithActorMotion& Motion)
{
	if (!Game())
	{
		return;
	}
	float At[3], Dir[3];
	ToXray(Position, At);
	ToXray(FRotator(0.0f, YawDegrees, 0.0f).Vector(), Dir, 1.0f);
	NoolithActorMotion M;
	M.moving = Motion.bMoving;
	M.running = Motion.bRunning;
	M.sprinting = Motion.bSprinting;
	M.jumped = Motion.bJumped;
	noolith_game_update_actor(Game(), Engine, DeltaSeconds, At, FMath::Atan2(Dir[0], Dir[2]), &M);
}

FNoolithPostProcess FNoolithScriptEngine::UpdatePostEffectors(float DeltaSeconds)
{
	FNoolithPostProcess Out;
	NoolithPostProcess Info = {};
	if (!Engine || !noolith_engine_update_post_effectors(Engine, DeltaSeconds, &Info))
	{
		return Out;
	}
	Out.bActive = !Info.identity;
	Out.Base = FLinearColor(Info.color_base[0], Info.color_base[1], Info.color_base[2]);
	Out.GrayColor = FLinearColor(Info.color_gray[0], Info.color_gray[1], Info.color_gray[2]);
	Out.Add = FLinearColor(Info.color_add[0], Info.color_add[1], Info.color_add[2]);
	Out.Gray = Info.gray;
	Out.Blur = Info.blur;
	Out.DualityH = Info.duality_h;
	Out.DualityV = Info.duality_v;
	Out.NoiseIntensity = Info.noise_intensity;
	Out.NoiseGrain = Info.noise_grain;
	Out.NoiseFps = Info.noise_fps;
	return Out;
}

FNoolithWeaponFrame FNoolithScriptEngine::UpdateWeapon(float DeltaSeconds, const FVector& Eye, const FVector& Direction, const FNoolithShooterState& State)
{
	using namespace NoolithScriptEngineDetail;
	FNoolithWeaponFrame Out;
	if (!Game())
	{
		return Out;
	}
	float EyeX[3], DirX[3];
	ToXray(Eye, EyeX);
	ToXray(Direction.GetSafeNormal(), DirX, 1.0f);
	NoolithShooter Shooter;
	Shooter.velocity = State.Velocity * 0.01f;
	Shooter.angular_velocity = FMath::DegreesToRadians(State.AngularVelocity);
	Shooter.crouch = State.bCrouch;
	Shooter.accelerated = State.bAccelerated;
	// The crosshair spreads by the view's field of view.
	FNoolithScriptView View;
	const float ViewFov = Camera && Camera(View) ? View.Fov : 0.0f;
	NoolithWeaponFrame F = {};
	if (!noolith_game_update_weapon(Game(), Engine, DeltaSeconds, EyeX, DirX, &Shooter, ViewFov, &F))
	{
		return Out;
	}
	for (size_t i = 0; i < F.sound_count; ++i)
	{
		Out.Sounds.Add({ToF(F.sounds[i].file), F.sounds[i].volume, F.sounds[i].delay});
	}
	if (F.shot_count > 0)
	{
		Out.Shots.Append(F.shots, static_cast<int32>(F.shot_count));
	}
	Out.bShot = F.shot;
	Out.FlameParticles = ToF(F.flame_particles);
	Out.SmokeParticles = ToF(F.smoke_particles);
	Out.ShellParticles = ToF(F.shell_particles);
	Out.bLight = F.light;
	Out.LightColor = FLinearColor(F.light_color[0], F.light_color[1], F.light_color[2]);
	Out.LightRange = F.light_range;
	Out.LightTime = F.light_time;
	// The recoil this frame: X-Ray turns the view up by the climb (CWeaponShotEffector::ChangeHP).
	Out.RecoilPitch = FMath::RadiansToDegrees(F.recoil_pitch);
	Out.RecoilYaw = FMath::RadiansToDegrees(F.recoil_yaw);
	Out.bZoomed = F.zoomed;
	Out.ZoomFov = F.zoom_fov;
	Out.bScopeShown = F.scope_shown;
	return Out;
}

void FNoolithScriptEngine::ReleaseWeapon()
{
	if (Game())
	{
		noolith_game_release_weapon(Game(), Engine);
	}
}

namespace NoolithScriptEngineDetail
{
	FNoolithActorStatus ToStatus(const NoolithActorStatus& S)
	{
		FNoolithActorStatus Status;
		Status.Health = S.health;
		Status.Power = S.power;
		Status.Radiation = S.radiation;
		Status.Weight = S.weight;
		Status.MaxWeight = S.max_weight;
		Status.bCantWalk = S.cant_walk;
		Status.bCantSprint = S.cant_sprint;
		Status.bDead = S.dead;
		return Status;
	}
}

FNoolithActorStatus FNoolithScriptEngine::HitActor(const NoolithHit& Hit)
{
	NoolithActorStatus Status = {};
	if (Game() && noolith_game_hit_actor(Game(), Engine, &Hit, &Status))
	{
		return NoolithScriptEngineDetail::ToStatus(Status);
	}
	return GetActorStatus();
}

float FNoolithScriptEngine::GetActorHitProbability() const
{
	return Game() ? noolith_game_hit_probability(Game()) : 1.0f;
}

const NoolithBallistics& FNoolithScriptEngine::GetBallistics() const
{
	if (Game())
	{
		noolith_game_ballistics(Game(), &Ballistics);
	}
	return Ballistics;
}

const NoolithIni* FNoolithScriptEngine::GetSystemIni() const
{
	if (!SystemIni && Game())
	{
		SystemIni = noolith_game_system_ini(Game());
	}
	return SystemIni;
}

void FNoolithScriptEngine::SetDifficulty(int32 Difficulty)
{
	if (Game())
	{
		noolith_game_set_difficulty(Game(), FMath::Clamp(Difficulty, 0, 3));
	}
}

bool FNoolithScriptEngine::GetHands(NoolithHands& Out) const
{
	return Game() && noolith_game_hands(Game(), &Out);
}

void FNoolithScriptEngine::SetHandsMotionLength(float Seconds)
{
	if (Game())
	{
		noolith_game_hands_motion_length(Game(), Seconds);
	}
}

bool FNoolithScriptEngine::IsWeaponShown() const
{
	return !Engine || noolith_engine_weapon_shown(Engine);
}

FNoolithActorStatus FNoolithScriptEngine::GetActorStatus() const
{
	NoolithActorStatus Status = {};
	if (Game() && noolith_game_actor_status(Game(), &Status))
	{
		return NoolithScriptEngineDetail::ToStatus(Status);
	}
	return FNoolithActorStatus();
}

void FNoolithScriptEngine::SetGameUiActive(bool bActive)
{
	if (Engine && Game())
	{
		noolith_game_set_ui_active(Game(), Engine, bActive);
	}
}

bool FNoolithScriptEngine::IsGameUiActive() const
{
	return Engine && noolith_engine_game_ui_active(Engine);
}

bool FNoolithScriptEngine::GameUiKey(int32 Dik, bool bDown)
{
	return Engine && Game() && noolith_game_key(Game(), Engine, Dik, bDown);
}

bool FNoolithScriptEngine::IsGameDialogOpen() const
{
	return Engine && noolith_engine_game_dialog_open(Engine);
}

void FNoolithScriptEngine::CloseGameDialogs()
{
	if (Engine)
	{
		noolith_engine_close_game_dialogs(Engine);
	}
}

TArray<uint32> FNoolithScriptEngine::TakeDroppedItems()
{
	TArray<uint32> Out;
	if (Game())
	{
		noolith_game_take_dropped(Game(), [](void* User, uint32_t Id) { static_cast<TArray<uint32>*>(User)->Add(Id); }, &Out);
	}
	return Out;
}

namespace NoolithScriptEngineDetail
{
	void AddWorldItem(void* User, const NoolithWorldItem* Item)
	{
		FNoolithWorldItem& W = static_cast<TArray<FNoolithWorldItem>*>(User)->AddDefaulted_GetRef();
		W.Id = Item->id;
		W.Section = ToF(Item->section);
		W.Position[0] = Item->position[0];
		W.Position[1] = Item->position[1];
		W.Position[2] = Item->position[2];
	}
}

TArray<FNoolithWorldItem> FNoolithScriptEngine::GetWorldItems() const
{
	TArray<FNoolithWorldItem> Out;
	if (Game())
	{
		noolith_game_world_items(Game(), &NoolithScriptEngineDetail::AddWorldItem, &Out);
	}
	return Out;
}

bool FNoolithScriptEngine::FindWorldItem(uint32 Id, FNoolithWorldItem& Out) const
{
	TArray<FNoolithWorldItem> Found;
	if (!Game() || !noolith_game_world_item(Game(), Id, &NoolithScriptEngineDetail::AddWorldItem, &Found) || Found.Num() == 0)
	{
		return false;
	}
	Out = Found[0];
	return true;
}

uint32 FNoolithScriptEngine::AddSpawnedWorldItem(const FString& Section, const FString& SpawnKey, const float Position[3])
{
	const NoolithScriptEngineDetail::FUtf8Text SectionText(Section), KeyText(SpawnKey);
	return Game() ? noolith_game_world_add_spawned(Game(), SectionText.Str(), KeyText.Str(), Position) : 0u;
}

uint32 FNoolithScriptEngine::AddNewWorldItem(const FString& Section, const float Position[3])
{
	const NoolithScriptEngineDetail::FUtf8Text SectionText(Section);
	return Game() ? noolith_game_world_add_new(Game(), SectionText.Str(), Position) : 0u;
}

void FNoolithScriptEngine::TakeWorldItem(uint32 Id)
{
	if (Game())
	{
		noolith_game_world_take(Game(), Id);
	}
}

void FNoolithScriptEngine::MoveWorldItem(uint32 Id, const float Position[3])
{
	if (Game())
	{
		noolith_game_world_move(Game(), Id, Position);
	}
}

void FNoolithScriptEngine::SetWorldLevel(const FString& Level)
{
	if (Game())
	{
		const NoolithScriptEngineDetail::FUtf8Text Text(Level.ToLower());
		noolith_game_set_world_level(Game(), Text.Str());
	}
}

uint32 FNoolithScriptEngine::UpdatePickup(const FVector& Feet, const FVector& Eye, const FVector& Direction, TFunctionRef<bool(uint32 Id)> Visible)
{
	if (!Game())
	{
		return 0;
	}
	float A[3], E[3], D[3];
	ToXray(Feet, A);
	ToXray(Eye, E);
	ToXray(Direction.GetSafeNormal(), D, 1.0f);
	return noolith_game_update_pickup(Game(), Engine, A, E, D, [](void* User, uint32_t Id) { return (*static_cast<TFunctionRef<bool(uint32 Id)>*>(User))(Id); }, &Visible);
}

bool FNoolithScriptEngine::PeekUseRequest() const
{
	return Game() && noolith_game_peek_use_request(Game());
}

bool FNoolithScriptEngine::TakeUseRequest()
{
	return Game() && noolith_game_take_use_request(Game());
}

bool FNoolithScriptEngine::TryTalk(uint16 Id)
{
	return Engine && noolith_engine_start_talk(Engine, Id);
}

bool FNoolithScriptEngine::TrySearch(uint16 Id)
{
	return Engine && noolith_engine_start_search(Engine, Id);
}

void FNoolithScriptEngine::ShowUseTip(uint16 LookedAt)
{
	if (Engine && Game())
	{
		noolith_game_show_use_tip(Game(), Engine, LookedAt);
	}
}

bool FNoolithScriptEngine::IsTalking() const
{
	return Engine && noolith_engine_is_talking(Engine);
}

bool FNoolithScriptEngine::PickUp(uint32 Id)
{
	return Game() && noolith_game_pick_up(Game(), Engine, Id);
}

FString FNoolithScriptEngine::GetWorldJson() const
{
	return Game() ? NoolithScriptEngineDetail::ToF(noolith_game_world_json(Game())) : FString();
}

bool FNoolithScriptEngine::SetWorldJson(const FString& Json)
{
	const NoolithScriptEngineDetail::FUtf8Text Text(Json);
	return Game() && noolith_game_set_world_json(Game(), Text.Str());
}

bool FNoolithScriptEngine::UiMouseMove(float X, float Y)
{
	return Engine && noolith_engine_ui_mouse_move(Engine, X, Y);
}

bool FNoolithScriptEngine::UiMouseButton(int32 Button, bool bDown)
{
	return Engine && noolith_engine_ui_mouse_button(Engine, Button, bDown);
}

bool FNoolithScriptEngine::UiMouseWheel(float Delta)
{
	return Engine && noolith_engine_ui_mouse_wheel(Engine, Delta);
}

bool FNoolithScriptEngine::UiKey(int32 Dik, bool bDown)
{
	return Engine && noolith_engine_ui_key(Engine, Dik, bDown);
}

bool FNoolithScriptEngine::UiKeyHold(int32 Dik)
{
	return Engine && noolith_engine_ui_key_hold(Engine, Dik);
}

bool FNoolithScriptEngine::UiTextInput(const FString& Text)
{
	const NoolithScriptEngineDetail::FUtf8Text Utf8(Text);
	return Engine && noolith_engine_ui_text_input(Engine, Utf8.Str());
}

FString FNoolithScriptEngine::GetSavesDir() const
{
	return NoolithScriptEngineDetail::ScriptSavesDir(DataDir);
}

uint64 FNoolithScriptEngine::GetGameTime() const
{
	return Engine ? noolith_engine_game_time(Engine) : 0u;
}

int32 FNoolithScriptEngine::DikFromKeyName(const FString& Name)
{
	const NoolithScriptEngineDetail::FUtf8Text Text(Name);
	return noolith_key_from_name(Text.Str());
}

void FNoolithScriptEngine::SetLevelName(const FString& Level)
{
	if (Engine)
	{
		const NoolithScriptEngineDetail::FUtf8Text Text(Level.ToLower());
		noolith_engine_set_level_name(Engine, Text.Str());
	}
}

void FNoolithScriptEngine::Advance(float DeltaSeconds)
{
	// CRenderDevice's frame timing: the delta in whole milliseconds, time_global() their sum.
	const float Seconds = FMath::Max(0.0f, DeltaSeconds);
	DeltaMs = static_cast<uint32>(FMath::RoundToInt(Seconds * 1000.0f));
	if (Engine)
	{
		noolith_engine_advance(Engine, Seconds);
	}
}

bool FNoolithScriptEngine::SpawnObject(uint16 Id, const FString& Name, const FString& Section, const FVector& Position, const FVector& Direction)
{
	if (!Engine)
	{
		return false;
	}
	const NoolithScriptEngineDetail::FUtf8Text NameText(Name), SectionText(Section);
	NoolithObjectSpawn Spawn = {};
	Spawn.id = Id;
	Spawn.name = NameText.Str();
	Spawn.section = SectionText.Str();
	Spawn.clsid = -1;
	ToXray(Position, Spawn.position);
	ToXray(Direction, Spawn.direction, 1.0f);
	return noolith_engine_spawn_object(Engine, &Spawn);
}

void FNoolithScriptEngine::UpdateObject(uint16 Id, const FVector& Position, const FVector& Direction)
{
	if (!Engine)
	{
		return;
	}
	float P[3], D[3];
	ToXray(Position, P);
	ToXray(Direction, D, 1.0f);
	noolith_engine_update_object(Engine, Id, DeltaMs, P, D);
}

void FNoolithScriptEngine::DestroyObject(uint16 Id)
{
	if (Engine)
	{
		noolith_engine_destroy_object(Engine, Id);
	}
}

bool FNoolithScriptEngine::IsObjectRunning(uint16 Id) const
{
	return Engine && noolith_engine_object_running(Engine, Id);
}
