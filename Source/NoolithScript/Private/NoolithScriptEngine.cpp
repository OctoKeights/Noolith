#include "NoolithScriptEngine.h"

#include "CoreGlobals.h"
#include "HAL/FileManager.h"
#include "Math/RotationMatrix.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

#include "NoolithData/Ini.h"
#include "Core/ScriptCore.h"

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
		case noolith::script::LogLevel::Error: UE_LOG(LogNoolithScript, Error, TEXT("%s"), *Line); break;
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
		TArray<uint8> Bytes;
		if (!FFileHelper::LoadFileToArray(Bytes, *NoolithScriptEngineDetail::ToF(Path), FILEREAD_Silent))
		{
			return false;
		}
		Text.assign(reinterpret_cast<const char*>(Bytes.GetData()), Bytes.Num());
		return true;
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
	Engine.Reset();
	Host.Reset();
}

void FNoolithScriptEngine::ToXray(const FVector& V, float Out[3], float Scale)
{
	Out[0] = static_cast<float>(V.Y * Scale);
	Out[1] = static_cast<float>(V.Z * Scale);
	Out[2] = static_cast<float>(V.X * Scale);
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
	return bOk;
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
