#include "NoolithEnvironment.h"
#include "Noolith.h"
#include "NoolithAssetSubsystem.h"

#include "Components/DirectionalLightComponent.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Engine/DirectionalLight.h"
#include "Engine/ExponentialHeightFog.h"
#include "Engine/PostProcessVolume.h"
#include "Engine/SkyLight.h"
#include "Engine/StaticMesh.h"
#include "Engine/StaticMeshActor.h"
#include "Engine/TextureCube.h"
#include "Components/StaticMeshComponent.h"
#include "Camera/PlayerCameraManager.h"
#include "GameFramework/PlayerController.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Engine/World.h"
#include "EngineUtils.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "UObject/UnrealType.h"

static TAutoConsoleVariable<int32> CVarNoolithEnvironment(
	TEXT("noolith.Environment"),
	1,
	TEXT("Drive the sun, sky light and fog from the game's day/night cycle and weather (0 = leave the map's lighting alone)."));

static TAutoConsoleVariable<float> CVarNoolithTimeFactor(
	TEXT("noolith.TimeFactor"),
	-1.0f,
	TEXT("Game time speed (game seconds per real second). -1 = the game's alife.ltx time_factor (10 in Call of Pripyat); 0 = stop the clock."));

static TAutoConsoleVariable<float> CVarNoolithSunIntensity(
	TEXT("noolith.SunIntensity"),
	10.0f,
	TEXT("Sun illuminance (lux) for a weather sun_color of 1.0."));

static TAutoConsoleVariable<float> CVarNoolithExposure(
	TEXT("noolith.Exposure"),
	-0.5f,
	TEXT("Exposure compensation in stops (EV) on top of Unreal's eye adaptation: below 0 darker, above 0 brighter."));

static TAutoConsoleVariable<float> CVarNoolithSkyIntensity(
	TEXT("noolith.SkyIntensity"),
	1.0f,
	TEXT("Sky light intensity for the game's hemisphere colour (X-Ray uses 2 x hemisphere_color as its sky ambient)."));

static TAutoConsoleVariable<int32> CVarNoolithGameSky(
	TEXT("noolith.GameSky"),
	1,
	TEXT("Draw the game's own sky (its cube maps, blended by the weather) instead of Unreal's sky atmosphere (0 = sky atmosphere)."));

static TAutoConsoleVariable<int32> CVarNoolithSkyAtmosphere(
	TEXT("noolith.SkyAtmosphere"),
	0,
	TEXT("Keep Unreal's sky atmosphere on together with the game's sky (1): its aerial perspective (distance haze) on the level and its light in the sky light. ")
	TEXT("0 = the game's sky replaces it, as in X-Ray."));

static TAutoConsoleVariable<int32> CVarNoolithSkyFog(
	TEXT("noolith.SkyFog"),
	0,
	TEXT("Let the height fog cover the game's sky too (1). 0 = the sky stays clear of fog, as in X-Ray."));

static TAutoConsoleVariable<int32> CVarNoolithWeatherFog(
	TEXT("noolith.WeatherFog"),
	1,
	TEXT("Drive the height fog from the weather (1). 0 = leave the fog as it's set up in the map (Unreal's own settings)."));

static TAutoConsoleVariable<float> CVarNoolithSkyDomeIntensity(
	TEXT("noolith.SkyDomeIntensity"),
	1.0f,
	TEXT("Brightness of the game's sky (multiplies the weather's sky_color)."));

static TAutoConsoleVariable<int32> CVarNoolithDynamicWeather(
	TEXT("noolith.DynamicWeather"),
	1,
	TEXT("Let the weather change by itself every game hour, by the game's dynamic weather chances (Call of Pripyat). 0 = keep the current weather."));

static TAutoConsoleVariable<int32> CVarNoolithClouds(
	TEXT("noolith.Clouds"),
	1,
	TEXT("Draw the game's moving cloud layer over its sky (0 = off)."));

static TAutoConsoleVariable<float> CVarNoolithFogScale(
	TEXT("noolith.FogScale"),
	0.25f,
	TEXT("Multiplier on the fog density derived from the weather's fog_distance/fog_density (0 = no weather fog)."));

namespace
{
	constexpr float DayLength = 24.0f * 3600.0f;

	FString GameName()
	{
		IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.Game"));
		return Var ? Var->GetString() : FString();
	}

	/**
	 * X-Ray LTX files: [section] or [section]:parent1,parent2, key = value, ';' comments and
	 * #include "file" (relative to the including file). Sections inherit their parents' keys.
	 */
	struct FLtx
	{
		TMap<FString, TMap<FString, FString>> Own;
		TMap<FString, TArray<FString>> Parents;

		void Load(const FString& File, int32 Depth = 0)
		{
			FString Text;
			if (Depth > 16 || !FFileHelper::LoadFileToString(Text, *File))
			{
				return;
			}
			TArray<FString> Lines;
			Text.ParseIntoArrayLines(Lines);
			TMap<FString, FString>* Current = nullptr;
			for (FString Line : Lines)
			{
				Line.TrimStartAndEndInline();
				if (Line.StartsWith(TEXT("#include")))
				{
					int32 Open, Close;
					if (Line.FindChar(TEXT('"'), Open) && Line.FindLastChar(TEXT('"'), Close) && Close > Open)
					{
						Load(FPaths::Combine(FPaths::GetPath(File), Line.Mid(Open + 1, Close - Open - 1)), Depth + 1);
					}
					continue;
				}
				int32 Comment;
				if (Line.FindChar(TEXT(';'), Comment))
				{
					Line.LeftInline(Comment);
					Line.TrimEndInline();
				}
				if (Line.IsEmpty())
				{
					continue;
				}
				if (Line.StartsWith(TEXT("[")))
				{
					int32 Close;
					if (!Line.FindChar(TEXT(']'), Close))
					{
						continue;
					}
					const FString Name = Line.Mid(1, Close - 1).TrimStartAndEnd().ToLower();
					Current = &Own.FindOrAdd(Name);
					const FString Rest = Line.Mid(Close + 1).TrimStartAndEnd();
					if (Rest.StartsWith(TEXT(":")))
					{
						TArray<FString> Names;
						Rest.Mid(1).ParseIntoArray(Names, TEXT(","), true);
						TArray<FString>& List = Parents.FindOrAdd(Name);
						for (const FString& Parent : Names)
						{
							List.Add(Parent.TrimStartAndEnd().ToLower());
						}
					}
					continue;
				}
				FString Key, Value;
				if (Current && Line.Split(TEXT("="), &Key, &Value))
				{
					Current->Add(Key.TrimStartAndEnd().ToLower(), Value.TrimStartAndEnd());
				}
			}
		}

		/** The section with inherited keys; nullptr if it doesn't exist. */
		bool Resolve(const FString& Name, TMap<FString, FString>& Out, int32 Depth = 0) const
		{
			const TMap<FString, FString>* Section = Own.Find(Name.ToLower());
			if (!Section || Depth > 16)
			{
				return false;
			}
			if (const TArray<FString>* List = Parents.Find(Name.ToLower()))
			{
				for (const FString& Parent : *List)
				{
					Resolve(Parent, Out, Depth + 1);
				}
			}
			for (const TPair<FString, FString>& Pair : *Section)
			{
				Out.Add(Pair.Key, Pair.Value);
			}
			return true;
		}
	};

	TMap<FString, TMap<FString, FString>> ReadLtx(const FString& File)
	{
		FLtx Ltx;
		Ltx.Load(File);
		TMap<FString, TMap<FString, FString>> Sections;
		for (const TPair<FString, TMap<FString, FString>>& Pair : Ltx.Own)
		{
			Ltx.Resolve(Pair.Key, Sections.Add(Pair.Key));
		}
		return Sections;
	}

	/** The game's config folder ("configs" in Clear Sky and Call of Pripyat, "config" in Shadow of Chernobyl). */
	FString ConfigDir(const FString& DataDir)
	{
		for (const TCHAR* Name : {TEXT("configs"), TEXT("config")})
		{
			const FString Dir = FPaths::Combine(DataDir, Name);
			if (IFileManager::Get().DirectoryExists(*Dir))
			{
				return Dir;
			}
		}
		return FPaths::Combine(DataDir, TEXT("configs"));
	}

	TArray<float> Numbers(const FString* Value)
	{
		TArray<float> Out;
		if (Value)
		{
			TArray<FString> Parts;
			Value->ParseIntoArray(Parts, TEXT(","), true);
			for (const FString& Part : Parts)
			{
				Out.Add(FCString::Atof(*Part.TrimStartAndEnd()));
			}
		}
		return Out;
	}

	FLinearColor LtxColor(const TMap<FString, FString>& Section, const TCHAR* Key)
	{
		const TArray<float> N = Numbers(Section.Find(Key));
		return N.Num() >= 3 ? FLinearColor(N[0], N[1], N[2]) : FLinearColor::Black;
	}

	float Number(const TMap<FString, FString>& Section, const TCHAR* Key, float Default)
	{
		const TArray<float> N = Numbers(Section.Find(Key));
		return N.Num() >= 1 ? N[0] : Default;
	}

	/** "9:00:00" or "21:30" -> seconds; -1 if not a time. */
	float ParseTime(const FString& Text)
	{
		TArray<FString> Parts;
		Text.ParseIntoArray(Parts, TEXT(":"), true);
		if (Parts.Num() < 2 || !Parts[0].IsNumeric() || !Parts[1].IsNumeric())
		{
			return -1.0f;
		}
		const float Seconds = Parts.Num() > 2 ? FCString::Atof(*Parts[2]) : 0.0f;
		return FCString::Atof(*Parts[0]) * 3600.0f + FCString::Atof(*Parts[1]) * 60.0f + Seconds;
	}

	/** X-Ray Fvector::setHP (heading, pitch in radians), then X-Ray (x right, y up, z forward) -> Unreal (z, x, y). */
	FVector XrayDirectionFromHP(float H, float P)
	{
		const float X = -FMath::Cos(P) * FMath::Sin(H);
		const float Y = FMath::Sin(P);
		const float Z = FMath::Cos(P) * FMath::Cos(H);
		return FVector(Z, X, Y).GetSafeNormal();
	}

	/**
	 * CEnvDescriptorMixer::calculate_dynamic_sun_dir: the sun's real position for the game time at
	 * the Zone (latitude 50.27, longitude -30.4 as in the game), plus a fade for sunrise/sunset.
	 */
	FVector DynamicSunDirection(float GameTime, float AzimuthRadians, float& OutBlend)
	{
		float G = (360.0f / 365.25f) * (180.0f + GameTime / DayLength);
		G = FMath::DegreesToRadians(G);

		const float D = 0.396372f - 22.91327f * FMath::Cos(G) + 4.02543f * FMath::Sin(G) - 0.387205f * FMath::Cos(2 * G) +
			0.051967f * FMath::Sin(2 * G) - 0.154527f * FMath::Cos(3 * G) + 0.084798f * FMath::Sin(3 * G);
		const float TC = 0.004297f + 0.107029f * FMath::Cos(G) - 1.837877f * FMath::Sin(G) - 0.837378f * FMath::Cos(2 * G) -
			2.340475f * FMath::Sin(2 * G);

		const float Longitude = -30.4f;
		float SHA = (GameTime / (DayLength / 24.0f) - 12.0f) * 15.0f + Longitude + TC;
		if (SHA > 180.0f)
		{
			SHA -= 360.0f;
		}
		if (SHA < -180.0f)
		{
			SHA += 360.0f;
		}

		const float LatitudeR = FMath::DegreesToRadians(50.27f);
		const float DR = FMath::DegreesToRadians(D);
		const float CosSZA = FMath::Clamp(FMath::Sin(LatitudeR) * FMath::Sin(DR) + FMath::Cos(LatitudeR) * FMath::Cos(DR) * FMath::Cos(FMath::DegreesToRadians(SHA)), -1.0f, 1.0f);
		const float SZA = FMath::Acos(CosSZA);
		float SEA = UE_PI / 2.0f - SZA;

		float CosAZ = 0.0f;
		const float SinSZAxCosLat = FMath::Sin(SZA) * FMath::Cos(LatitudeR);
		if (!FMath::IsNearlyZero(SinSZAxCosLat))
		{
			CosAZ = (FMath::Sin(DR) - FMath::Sin(LatitudeR) * FMath::Cos(SZA)) / SinSZAxCosLat;
		}
		CosAZ = FMath::Clamp(CosAZ, -1.0f, 1.0f);
		float AZ = FMath::Acos(CosAZ) + AzimuthRadians;

		const float MinElevation = FMath::DegreesToRadians(1.0f), FullElevation = FMath::DegreesToRadians(3.0f);
		SEA = FMath::Max(SEA, MinElevation);
		OutBlend = FMath::Clamp((SEA - MinElevation) / (FullElevation - MinElevation), 0.0f, 1.0f);
		SEA = -SEA;
		if (SHA < 0.0f)
		{
			AZ = 2.0f * UE_PI - AZ;
		}
		return XrayDirectionFromHP(AZ, SEA);
	}

	FLinearColor Normalised(const FLinearColor& C, float& OutBrightness)
	{
		const FLinearColor Clamped(FMath::Max(0.0f, C.R), FMath::Max(0.0f, C.G), FMath::Max(0.0f, C.B));
		OutBrightness = FMath::Max3(Clamped.R, Clamped.G, Clamped.B);
		return OutBrightness > KINDA_SMALL_NUMBER ? Clamped / OutBrightness : FLinearColor::White;
	}
}

UNoolithEnvironmentSubsystem* UNoolithEnvironmentSubsystem::Get(const UWorld* World)
{
	return World ? World->GetSubsystem<UNoolithEnvironmentSubsystem>() : nullptr;
}

bool UNoolithEnvironmentSubsystem::DoesSupportWorldType(const EWorldType::Type WorldType) const
{
	return WorldType == EWorldType::Game || WorldType == EWorldType::PIE;
}

TStatId UNoolithEnvironmentSubsystem::GetStatId() const
{
	RETURN_QUICK_DECLARE_CYCLE_STAT(UNoolithEnvironmentSubsystem, STATGROUP_Tickables);
}

void UNoolithEnvironmentSubsystem::OnWorldBeginPlay(UWorld& InWorld)
{
	Super::OnWorldBeginPlay(InWorld);
	bBegun = true;
}

float UNoolithEnvironmentSubsystem::GetTimeFactor() const
{
	const float Override = CVarNoolithTimeFactor.GetValueOnGameThread();
	return Override >= 0.0f ? Override : GameTimeFactor;
}

void UNoolithEnvironmentSubsystem::SetTimeOfDay(float Seconds)
{
	TimeOfDay = FMath::Fmod(FMath::Fmod(Seconds, DayLength) + DayLength, DayLength);
	Apply();
}

FString UNoolithEnvironmentSubsystem::Describe() const
{
	const int32 Minutes = FMath::FloorToInt(TimeOfDay / 60.0f);
	return FString::Printf(TEXT("%02d:%02d (%s, x%g)"), Minutes / 60, Minutes % 60,
		WeatherName.IsEmpty() ? TEXT("no weather") : *WeatherName, GetTimeFactor());
}

namespace
{
	FString NewStyleWeatherFile(const FString& DataDir, const FString& Name); // below
}

void UNoolithEnvironmentSubsystem::LoadGameSettings()
{
	LoadedGame = GameName();
	Keys.Reset();
	WeatherName.Reset();

	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(GetWorld());
	if (!Assets)
	{
		return;
	}
	const FString DataDir = Assets->GetGameDataDir();

	// Game clock (alife.ltx): time_factor and start_time.
	const TMap<FString, TMap<FString, FString>> Alife = ReadLtx(FPaths::Combine(ConfigDir(DataDir), TEXT("alife.ltx")));
	if (const TMap<FString, FString>* Section = Alife.Find(TEXT("alife")))
	{
		GameTimeFactor = Number(*Section, TEXT("time_factor"), GameTimeFactor);
		if (const FString* Start = Section->Find(TEXT("start_time")))
		{
			const float Seconds = ParseTime(*Start);
			if (Seconds >= 0.0f)
			{
				TimeOfDay = Seconds;
			}
		}
	}

	// Call of Pripyat's dynamic weather: [dynamic_default] state = chance; state "clear" is the
	// weather file default_clear.ltx, and so on.
	WeatherGraph.Reset();
	{
		const TMap<FString, TMap<FString, FString>> Graphs =
			ReadLtx(FPaths::Combine(ConfigDir(DataDir), TEXT("environment"), TEXT("dynamic_weather_graphs.ltx")));
		if (const TMap<FString, FString>* Graph = Graphs.Find(TEXT("dynamic_default")))
		{
			for (const TPair<FString, FString>& State : *Graph)
			{
				const FString Weather = IFileManager::Get().FileExists(*NewStyleWeatherFile(DataDir, TEXT("default_") + State.Key))
					? TEXT("default_") + State.Key : State.Key;
				if (IFileManager::Get().FileExists(*NewStyleWeatherFile(DataDir, Weather)))
				{
					WeatherGraph.Add({Weather, FCString::Atof(*State.Value)});
				}
			}
		}
	}

	// The game's default weather: "default" in Shadow of Chernobyl and Clear Sky, "default_clear"
	// in Call of Pripyat.
	for (const TCHAR* Name : {TEXT("default"), TEXT("default_clear"), TEXT("[default]")})
	{
		if (SetWeather(Name))
		{
			return;
		}
	}
	const TArray<FString> Names = WeatherNames();
	if (Names.Num() == 0 || !SetWeather(Names[0]))
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: no weather found for %s. The map's lighting is left as it is."), *LoadedGame);
	}
}

namespace
{
	/** One hour of a weather from its section. bOldStyle: Shadow of Chernobyl / Clear Sky keys. */
	FNoolithWeatherKey MakeKey(float Time, const TMap<FString, FString>& S, bool bOldStyle)
	{
		FNoolithWeatherKey Key;
		Key.Time = Time;
		Key.SunColor = LtxColor(S, TEXT("sun_color"));
		Key.HemiColor = S.Contains(TEXT("hemisphere_color")) ? LtxColor(S, TEXT("hemisphere_color")) : LtxColor(S, TEXT("hemi_color"));
		Key.SkyColor = LtxColor(S, TEXT("sky_color"));
		if (bOldStyle)
		{
			Key.SkyColor *= 0.5f; // CEnvDescriptor::load: old-style sky_color is halved
		}
		Key.FogColor = LtxColor(S, TEXT("fog_color"));
		Key.FogDensity = Number(S, TEXT("fog_density"), 0.0f);
		Key.FogDistance = Number(S, TEXT("fog_distance"), 1000.0f);
		Key.RainDensity = FMath::Clamp(Number(S, TEXT("rain_density"), 0.0f), 0.0f, 1.0f);
		Key.SunAzimuth = Number(S, TEXT("sun_azimuth"), 0.0f);
		Key.SkyRotation = FMath::DegreesToRadians(Number(S, TEXT("sky_rotation"), 0.0f));
		if (const FString* Sky = S.Find(TEXT("sky_texture")))
		{
			Key.SkyTexture = *Sky;
		}
		// CEnvDescriptor::load: clouds_color = r, g, b, a[, multiplier]; rgb x 0.5 x multiplier.
		const TArray<float> Clouds = Numbers(S.Find(TEXT("clouds_color")));
		if (Clouds.Num() >= 4)
		{
			const float Multiplier = Clouds.Num() >= 5 ? Clouds[4] : 1.0f;
			Key.CloudsColor = FLinearColor(Clouds[0] * 0.5f * Multiplier, Clouds[1] * 0.5f * Multiplier, Clouds[2] * 0.5f * Multiplier, Clouds[3]);
		}
		if (const FString* CloudsTexture = S.Find(TEXT("clouds_texture")))
		{
			Key.CloudsTexture = *CloudsTexture;
		}
		if (const FString* Ambient = S.Find(bOldStyle ? TEXT("env_ambient") : TEXT("ambient")))
		{
			Key.Ambient = Ambient->ToLower();
		}
		const TArray<float> SunDir = Numbers(S.Find(TEXT("sun_dir")));
		if (SunDir.Num() >= 2)
		{
			// X-Ray: sun_dir.setHP(deg2rad(y), deg2rad(x)); the weather's own fixed sun.
			Key.bHasSunDir = true;
			Key.SunDir = XrayDirectionFromHP(FMath::DegreesToRadians(SunDir[1]), FMath::DegreesToRadians(SunDir[0]));
		}
		return Key;
	}

	/** Shadow of Chernobyl / Clear Sky: [weathers] in config(s)/weathers/environment.ltx. */
	bool LoadOldStyleWeathers(const FString& DataDir, FLtx& OutLtx)
	{
		const FString File = FPaths::Combine(ConfigDir(DataDir), TEXT("weathers"), TEXT("environment.ltx"));
		if (!IFileManager::Get().FileExists(*File))
		{
			return false;
		}
		OutLtx.Load(File);
		return OutLtx.Own.Contains(TEXT("weathers"));
	}

	/** Call of Pripyat: configs/environment/weathers/<name>.ltx. */
	FString NewStyleWeatherFile(const FString& DataDir, const FString& Name)
	{
		return FPaths::Combine(ConfigDir(DataDir), TEXT("environment"), TEXT("weathers"), Name + TEXT(".ltx"));
	}
}

TArray<FString> UNoolithEnvironmentSubsystem::WeatherNames() const
{
	TArray<FString> Names;
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(GetWorld());
	if (!Assets)
	{
		return Names;
	}
	const FString DataDir = Assets->GetGameDataDir();
	FLtx Ltx;
	if (LoadOldStyleWeathers(DataDir, Ltx))
	{
		for (const TPair<FString, FString>& Pair : Ltx.Own[TEXT("weathers")])
		{
			Names.Add(Pair.Key);
		}
	}
	TArray<FString> Files;
	IFileManager::Get().FindFiles(Files, *(FPaths::GetPath(NewStyleWeatherFile(DataDir, TEXT("x"))) / TEXT("*.ltx")), true, false);
	for (const FString& File : Files)
	{
		Names.AddUnique(FPaths::GetBaseFilename(File).ToLower());
	}
	return Names;
}

bool UNoolithEnvironmentSubsystem::SetWeather(const FString& InName)
{
	return ChangeWeather(InName, false);
}

bool UNoolithEnvironmentSubsystem::BlendToWeather(const FString& InName)
{
	return ChangeWeather(InName, true);
}

bool UNoolithEnvironmentSubsystem::ChangeWeather(const FString& InName, bool bSmooth)
{
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(GetWorld());
	if (!Assets)
	{
		return false;
	}
	const FString DataDir = Assets->GetGameDataDir();
	const FString Name = InName.ToLower();
	TArray<FNoolithWeatherKey> NewKeys;

	// Shadow of Chernobyl / Clear Sky: the weather names a section listing "hh:mm:ss = section".
	FLtx Ltx;
	if (LoadOldStyleWeathers(DataDir, Ltx))
	{
		if (const FString* CycleSection = Ltx.Own[TEXT("weathers")].Find(Name))
		{
			TMap<FString, FString> Cycle;
			Ltx.Resolve(*CycleSection, Cycle);
			for (const TPair<FString, FString>& Hour : Cycle)
			{
				const float Time = ParseTime(Hour.Key);
				TMap<FString, FString> Section;
				if (Time >= 0.0f && Ltx.Resolve(Hour.Value, Section))
				{
					NewKeys.Add(MakeKey(Time, Section, true));
				}
			}
		}
	}

	// Call of Pripyat: one file per weather, one [hh:mm:ss] section per hour.
	if (NewKeys.Num() == 0)
	{
		for (const TPair<FString, TMap<FString, FString>>& Section : ReadLtx(NewStyleWeatherFile(DataDir, Name)))
		{
			const float Time = ParseTime(Section.Key);
			if (Time >= 0.0f)
			{
				NewKeys.Add(MakeKey(Time, Section.Value, false));
			}
		}
	}

	if (NewKeys.Num() == 0)
	{
		return false;
	}
	NewKeys.Sort([](const FNoolithWeatherKey& A, const FNoolithWeatherKey& B) { return A.Time < B.Time; });
	// Blending: X-Ray keeps the current state and mixes towards the new weather's next hour.
	TransitionLeft = 0.0f;
	if (bSmooth && bHasLastApplied && Keys.Num() > 0 && Name != WeatherName)
	{
		TransitionFrom = LastApplied;
		const int32 Next = NewKeys.IndexOfByPredicate([this](const FNoolithWeatherKey& K) { return K.Time > TimeOfDay; });
		const float NextTime = Next == INDEX_NONE ? NewKeys[0].Time + DayLength : NewKeys[Next].Time;
		TransitionTotal = FMath::Clamp(NextTime - TimeOfDay, 600.0f, 3600.0f);
		TransitionLeft = TransitionTotal;
	}
	Keys = MoveTemp(NewKeys);
	WeatherName = Name;
	UE_LOG(LogNoolith, Display, TEXT("Noolith: weather %s (%d keys), %s"), *WeatherName, Keys.Num(), *Describe());
	Apply();
	return true;
}

FNoolithWeatherKey UNoolithEnvironmentSubsystem::Evaluate(float Time) const
{
	// CEnvironment::SelectEnvs + TimeWeight: the keys before and after the time, wrapping at midnight.
	int32 Next = Keys.IndexOfByPredicate([Time](const FNoolithWeatherKey& K) { return K.Time >= Time; });
	if (Next == INDEX_NONE)
	{
		Next = 0;
	}
	const int32 Prev = (Next + Keys.Num() - 1) % Keys.Num();
	const FNoolithWeatherKey& A = Keys[Prev];
	const FNoolithWeatherKey& B = Keys[Next];

	const float Length = FMath::Fmod(B.Time - A.Time + DayLength, DayLength);
	const float Into = FMath::Fmod(Time - A.Time + DayLength, DayLength);
	const float F = Length > KINDA_SMALL_NUMBER ? FMath::Clamp(Into / Length, 0.0f, 1.0f) : 0.0f;

	FNoolithWeatherKey R;
	R.Time = Time;
	R.SunColor = FMath::Lerp(A.SunColor, B.SunColor, F);
	R.HemiColor = FMath::Lerp(A.HemiColor, B.HemiColor, F);
	R.SkyColor = FMath::Lerp(A.SkyColor, B.SkyColor, F);
	R.FogColor = FMath::Lerp(A.FogColor, B.FogColor, F);
	R.FogDensity = FMath::Lerp(A.FogDensity, B.FogDensity, F);
	R.FogDistance = FMath::Lerp(A.FogDistance, B.FogDistance, F);
	R.RainDensity = FMath::Lerp(A.RainDensity, B.RainDensity, F);
	R.SunAzimuth = FMath::Lerp(A.SunAzimuth, B.SunAzimuth, F);
	R.SkyRotation = FMath::Lerp(A.SkyRotation, B.SkyRotation, F);
	R.SkyTexture = A.SkyTexture;
	R.SkyTextureB = B.SkyTexture;
	R.SkyBlend = F;
	R.CloudsColor = FMath::Lerp(A.CloudsColor, B.CloudsColor, F);
	R.CloudsTexture = A.CloudsTexture;
	R.CloudsTextureB = B.CloudsTexture;
	R.Ambient = F < 0.5f ? A.Ambient : B.Ambient;
	R.bHasSunDir = A.bHasSunDir && B.bHasSunDir;
	if (R.bHasSunDir)
	{
		R.SunDir = FMath::Lerp(A.SunDir, B.SunDir, F).GetSafeNormal();
	}
	return R;
}

void UNoolithEnvironmentSubsystem::FindOrSpawnActors()
{
	UWorld* World = GetWorld();
	if (!World)
	{
		return;
	}
	if (!Sun.IsValid())
	{
		TActorIterator<ADirectionalLight> It(World);
		Sun = It ? *It : World->SpawnActor<ADirectionalLight>();
		if (Sun.IsValid())
		{
			Sun->GetRootComponent()->SetMobility(EComponentMobility::Movable);
			if (UDirectionalLightComponent* Light = Cast<UDirectionalLightComponent>(Sun->GetLightComponent()))
			{
				Light->SetAtmosphereSunLight(true);
			}
		}
		if (!TActorIterator<ASkyAtmosphere>(World))
		{
			World->SpawnActor<ASkyAtmosphere>();
		}
	}
	if (!Sky.IsValid())
	{
		TActorIterator<ASkyLight> It(World);
		Sky = It ? *It : World->SpawnActor<ASkyLight>();
		if (Sky.IsValid() && !It)
		{
			Sky->GetRootComponent()->SetMobility(EComponentMobility::Movable);
			if (FBoolProperty* RealTime = FindFProperty<FBoolProperty>(USkyLightComponent::StaticClass(), TEXT("bRealTimeCapture")))
			{
				RealTime->SetPropertyValue_InContainer(Sky->GetLightComponent(), true);
			}
		}
	}
	if (!Fog.IsValid())
	{
		TActorIterator<AExponentialHeightFog> It(World);
		Fog = It ? *It : World->SpawnActor<AExponentialHeightFog>();
	}
	if (!PostProcess.IsValid())
	{
		// Our own, everywhere, below any the map has (whose settings win where they overlap).
		FActorSpawnParameters Params;
		Params.ObjectFlags |= RF_Transient;
		PostProcess = World->SpawnActor<APostProcessVolume>(Params);
		if (PostProcess.IsValid())
		{
			PostProcess->bUnbound = true;
			PostProcess->Priority = -100.0f;
		}
	}
}

void UNoolithEnvironmentSubsystem::Apply()
{
	if (Keys.Num() == 0 || CVarNoolithEnvironment.GetValueOnGameThread() == 0)
	{
		return;
	}
	FindOrSpawnActors();
	FNoolithWeatherKey K = Evaluate(TimeOfDay);
	if (TransitionLeft > 0.0f && TransitionTotal > 0.0f)
	{
		// Mid-change: the weather we came from, mixed into the new one.
		const float F = FMath::Clamp(1.0f - TransitionLeft / TransitionTotal, 0.0f, 1.0f);
		const FNoolithWeatherKey& A = TransitionFrom;
		K.SunColor = FMath::Lerp(A.SunColor, K.SunColor, F);
		K.HemiColor = FMath::Lerp(A.HemiColor, K.HemiColor, F);
		K.SkyColor = FMath::Lerp(A.SkyColor, K.SkyColor, F);
		K.FogColor = FMath::Lerp(A.FogColor, K.FogColor, F);
		K.FogDensity = FMath::Lerp(A.FogDensity, K.FogDensity, F);
		K.FogDistance = FMath::Lerp(A.FogDistance, K.FogDistance, F);
		K.RainDensity = FMath::Lerp(A.RainDensity, K.RainDensity, F);
		K.CloudsColor = FMath::Lerp(A.CloudsColor, K.CloudsColor, F);
		// Two textures at a time: the old weather's main sky (and clouds) into the new one's.
		const bool bOldFirst = A.SkyBlend < 0.5f, bNewFirst = K.SkyBlend < 0.5f;
		const FString OldSky = bOldFirst ? A.SkyTexture : A.SkyTextureB;
		const FString NewSky = bNewFirst ? K.SkyTexture : K.SkyTextureB;
		const FString OldClouds = bOldFirst ? A.CloudsTexture : A.CloudsTextureB;
		const FString NewClouds = bNewFirst ? K.CloudsTexture : K.CloudsTextureB;
		K.SkyTexture = OldSky;
		K.SkyTextureB = NewSky;
		K.CloudsTexture = OldClouds;
		K.CloudsTextureB = NewClouds;
		K.SkyBlend = F;
		if (F < 0.5f)
		{
			K.Ambient = A.Ambient;
		}
	}
	LastApplied = K;
	bHasLastApplied = true;

	// Sun: X-Ray's dynamic sun (or the weather's fixed sun_dir), colour faded near the horizon.
	FLinearColor SunColor = K.SunColor;
	FVector SunDirection = K.SunDir;
	if (!K.bHasSunDir)
	{
		float Blend = 1.0f;
		SunDirection = DynamicSunDirection(TimeOfDay, FMath::DegreesToRadians(K.SunAzimuth), Blend);
		SunColor *= Blend;
	}
	if (Sun.IsValid())
	{
		float Brightness = 0.0f;
		const FLinearColor Tint = Normalised(SunColor, Brightness);
		Sun->SetActorRotation(SunDirection.Rotation()); // the light shines along its forward axis
		if (ULightComponent* Light = Sun->GetLightComponent())
		{
			Light->SetLightColor(Tint);
			Light->SetIntensity(Brightness * CVarNoolithSunIntensity.GetValueOnGameThread());
		}
	}

	// Sky light: X-Ray's sky ambient is 2 x hemisphere_color.
	if (Sky.IsValid())
	{
		float Brightness = 0.0f;
		const FLinearColor Tint = Normalised(K.HemiColor, Brightness);
		if (USkyLightComponent* Light = Sky->GetLightComponent())
		{
			Light->SetLightColor(Tint);
			Light->SetIntensity(2.0f * Brightness * CVarNoolithSkyIntensity.GetValueOnGameThread());
		}
	}

	if (PostProcess.IsValid())
	{
		PostProcess->Settings.bOverride_AutoExposureBias = true;
		PostProcess->Settings.AutoExposureBias = CVarNoolithExposure.GetValueOnGameThread();
	}

	CurrentAmbient = K.Ambient;
	ApplySky(K);

	// Fog: X-Ray fades linearly from fog_near = (1 - fog_density) * 0.85 * fog_distance to
	// fog_far = 0.99 * fog_distance. Unreal's fog is exponential: start at fog_near and pick the
	// density that reaches ~95% at fog_far (Unreal: transmittance = 2^-(density / 1000 * cm)).
	if (Fog.IsValid() && CVarNoolithWeatherFog.GetValueOnGameThread() != 0)
	{
		if (UExponentialHeightFogComponent* Component = Fog->GetComponent())
		{
			const float NearM = (1.0f - K.FogDensity) * 0.85f * K.FogDistance;
			const float FarM = 0.99f * K.FogDistance;
			const float SpanCm = FMath::Max((FarM - NearM) * 100.0f, 100.0f);
			Component->SetStartDistance(NearM * 100.0f);
			Component->SetFogHeightFalloff(0.001f); // X-Ray fog doesn't thin with height
			Component->SetFogDensity(CVarNoolithFogScale.GetValueOnGameThread() * 4.32f * 1000.0f / SpanCm);
			Component->SetFogInscatteringColor(K.FogColor);
			// X-Ray doesn't fog its sky; keep the fog off the sky dome (50 km away).
			if (FFloatProperty* Cutoff = FindFProperty<FFloatProperty>(UExponentialHeightFogComponent::StaticClass(), TEXT("FogCutoffDistance")))
			{
				const bool bClearSky = SkyDome.IsValid() && !SkyDome->IsHidden() && CVarNoolithSkyFog.GetValueOnGameThread() == 0;
				const float Wanted = bClearSky ? 2000000.0f : 0.0f;
				if (Cutoff->GetPropertyValue_InContainer(Component) != Wanted)
				{
					Cutoff->SetPropertyValue_InContainer(Component, Wanted);
					Component->MarkRenderStateDirty();
				}
			}
		}
	}
}

void UNoolithEnvironmentSubsystem::ApplySky(const FNoolithWeatherKey& K)
{
	UWorld* World = GetWorld();
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(World);
	if (!World || !Assets)
	{
		return;
	}

	// The two cube maps around the current time (X-Ray blends them by the time weight).
	auto LoadSky = [&](const FString& Name) -> UTextureCube*
	{
		if (Name.IsEmpty() || MissingSkies.Contains(Name))
		{
			return nullptr;
		}
		FString Error;
		UTextureCube* Cube = Cast<UTextureCube>(Assets->TryLoadTexture(Name, Error));
		if (!Cube)
		{
			MissingSkies.Add(Name);
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: sky %s: %s"), *Name, Error.IsEmpty() ? TEXT("not a cube map") : *Error);
		}
		return Cube;
	};
	const bool bWantGameSky = CVarNoolithGameSky.GetValueOnGameThread() != 0;
	UTextureCube* SkyA = bWantGameSky ? LoadSky(K.SkyTexture) : nullptr;
	UTextureCube* SkyB = bWantGameSky ? LoadSky(K.SkyTextureB) : nullptr;
	if (SkyA && !SkyB)
	{
		SkyB = SkyA;
	}
	const bool bGameSky = SkyA != nullptr;

	if (bGameSky && !SkyMaterial)
	{
		UMaterialInterface* Base = LoadObject<UMaterialInterface>(nullptr, TEXT("/Game/Noolith/Materials/M_NoolithSky.M_NoolithSky"));
		if (Base)
		{
			SkyMaterial = UMaterialInstanceDynamic::Create(Base, this);
		}
		else
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: /Game/Noolith/Materials/M_NoolithSky is missing; run noolith.CreateBaseMaterials. Using Unreal's sky."));
			CVarNoolithGameSky.AsVariable()->Set(0, ECVF_SetByCode);
			return;
		}
	}

	if (bGameSky && !SkyDome.IsValid())
	{
		// A large sphere that follows the camera, drawn with the sky material.
		UStaticMesh* Sphere = LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Sphere.Sphere"));
		AStaticMeshActor* Dome = Sphere ? World->SpawnActor<AStaticMeshActor>() : nullptr;
		if (Dome)
		{
			Dome->SetMobility(EComponentMobility::Movable);
			UStaticMeshComponent* Mesh = Dome->GetStaticMeshComponent();
			Mesh->SetStaticMesh(Sphere);
			Mesh->SetMaterial(0, SkyMaterial);
			Mesh->SetCollisionEnabled(ECollisionEnabled::NoCollision);
			Mesh->SetCastShadow(false);
			Mesh->bVisibleInRayTracing = false;
			Mesh->bAffectDistanceFieldLighting = false;
			Mesh->bAffectDynamicIndirectLighting = false;
			Dome->SetActorScale3D(FVector(100000.0f)); // 50 km radius
			Dome->Tags.Add(TEXT("Noolith")); // kept when a level clears the map
			SkyDome = Dome;
		}
	}

	// The game sky replaces Unreal's sky atmosphere, unless noolith.SkyAtmosphere keeps both
	// (the dome still covers the atmosphere's sky, but its haze and light remain).
	const bool bAtmosphere = !bGameSky || CVarNoolithSkyAtmosphere.GetValueOnGameThread() != 0;
	for (TActorIterator<ASkyAtmosphere> It(World); It; ++It)
	{
		if (USkyAtmosphereComponent* Atmosphere = It->GetComponent())
		{
			if (Atmosphere->IsVisible() != bAtmosphere)
			{
				Atmosphere->SetVisibility(bAtmosphere);
			}
		}
	}
	if (SkyDome.IsValid())
	{
		SkyDome->SetActorHiddenInGame(!bGameSky);
	}
	if (!bGameSky || !SkyDome.IsValid())
	{
		return;
	}

	if (APlayerController* PC = World->GetFirstPlayerController())
	{
		if (PC->PlayerCameraManager)
		{
			SkyDome->SetActorLocation(PC->PlayerCameraManager->GetCameraLocation());
		}
	}
	SkyMaterial->SetTextureParameterValue(TEXT("SkyA"), SkyA);
	SkyMaterial->SetTextureParameterValue(TEXT("SkyB"), SkyB);
	SkyMaterial->SetScalarParameterValue(TEXT("SkyBlend"), K.SkyBlend);
	SkyMaterial->SetScalarParameterValue(TEXT("SkyRotation"), K.SkyRotation);
	SkyMaterial->SetVectorParameterValue(TEXT("SkyColor"), K.SkyColor);
	SkyMaterial->SetScalarParameterValue(TEXT("SkyIntensity"), CVarNoolithSkyDomeIntensity.GetValueOnGameThread());

	// Clouds (the two hours' cloud textures, blended like the sky).
	auto LoadClouds = [&](const FString& Name) -> UTexture*
	{
		if (Name.IsEmpty() || MissingSkies.Contains(Name))
		{
			return nullptr;
		}
		FString Error;
		UTexture* Texture = Assets->TryLoadTexture(Name, Error);
		if (!Texture)
		{
			MissingSkies.Add(Name);
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: clouds %s: %s"), *Name, *Error);
		}
		return Texture;
	};
	UTexture* CloudsA = CVarNoolithClouds.GetValueOnGameThread() != 0 ? LoadClouds(K.CloudsTexture) : nullptr;
	UTexture* CloudsB = CloudsA ? LoadClouds(K.CloudsTextureB) : nullptr;
	if (!CloudsB)
	{
		CloudsB = CloudsA;
	}
	if (CloudsA)
	{
		SkyMaterial->SetTextureParameterValue(TEXT("CloudsA"), CloudsA);
		SkyMaterial->SetTextureParameterValue(TEXT("CloudsB"), CloudsB);
	}
	SkyMaterial->SetScalarParameterValue(TEXT("CloudsBlend"), K.SkyBlend);
	SkyMaterial->SetVectorParameterValue(TEXT("CloudsColor"), CloudsA ? K.CloudsColor : FLinearColor(0, 0, 0, 0));
}

void UNoolithEnvironmentSubsystem::Tick(float DeltaTime)
{
	Super::Tick(DeltaTime);
	if (!bBegun || CVarNoolithEnvironment.GetValueOnGameThread() == 0)
	{
		return;
	}
	if (LoadedGame != GameName())
	{
		LoadGameSettings(); // first tick, or noolith.Game changed
	}
	const float Previous = TimeOfDay;
	const float GameSeconds = DeltaTime * GetTimeFactor();
	TimeOfDay = FMath::Fmod(TimeOfDay + GameSeconds, DayLength);
	TransitionLeft = FMath::Max(0.0f, TransitionLeft - GameSeconds);
	UpdateDynamicWeather(Previous);
	Apply();
}

void UNoolithEnvironmentSubsystem::UpdateDynamicWeather(float PreviousTime)
{
	// Call of Pripyat's weather manager picks the next weather on the hour, by the graph's chances.
	if (WeatherGraph.Num() == 0 || CVarNoolithDynamicWeather.GetValueOnGameThread() == 0 || TransitionLeft > 0.0f)
	{
		return;
	}
	const int32 HourBefore = FMath::FloorToInt(PreviousTime / 3600.0f);
	const int32 HourNow = FMath::FloorToInt(TimeOfDay / 3600.0f);
	if (HourBefore == HourNow)
	{
		return;
	}
	float Total = 0.0f;
	for (const TPair<FString, float>& State : WeatherGraph)
	{
		Total += FMath::Max(0.0f, State.Value);
	}
	float Pick = FMath::FRandRange(0.0f, Total);
	for (const TPair<FString, float>& State : WeatherGraph)
	{
		Pick -= FMath::Max(0.0f, State.Value);
		if (Pick <= 0.0f)
		{
			if (State.Key != WeatherName)
			{
				UE_LOG(LogNoolith, Display, TEXT("Noolith: the weather turns %s"), *State.Key);
				ChangeWeather(State.Key, true);
			}
			break;
		}
	}
}

// ---- Ambient sounds ------------------------------------------------------------------------------

TArray<FNoolithAmbientChannel> UNoolithEnvironmentSubsystem::GetAmbientChannels(const FString& Ambient) const
{
	TArray<FNoolithAmbientChannel> Channels;
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(GetWorld());
	if (!Assets || Ambient.IsEmpty())
	{
		return Channels;
	}
	const FString Config = ConfigDir(Assets->GetGameDataDir());

	// Call of Pripyat / Clear Sky: environment/ambients.ltx + environment/sound_channels.ltx.
	// Shadow of Chernobyl / Clear Sky's old style: the weathers' LTX set (env_ambient.ltx etc.).
	FLtx New, Old;
	New.Load(FPaths::Combine(Config, TEXT("environment"), TEXT("ambients.ltx")));
	New.Load(FPaths::Combine(Config, TEXT("environment"), TEXT("sound_channels.ltx")));
	Old.Load(FPaths::Combine(Config, TEXT("weathers"), TEXT("environment.ltx")));
	auto Resolve = [&](const FString& Name, TMap<FString, FString>& Out)
	{
		return New.Resolve(Name, Out) || Old.Resolve(Name, Out);
	};

	auto ReadChannel = [](const TMap<FString, FString>& S, FNoolithAmbientChannel& C) -> bool
	{
		const FString* SoundList = S.Find(TEXT("sounds"));
		if (!SoundList)
		{
			return false;
		}
		TArray<FString> Names;
		SoundList->ParseIntoArray(Names, TEXT(","), true);
		for (FString& Name : Names)
		{
			Name.TrimStartAndEndInline();
			if (!Name.IsEmpty())
			{
				C.Sounds.Add(Name);
			}
		}
		const TArray<float> Dist = Numbers(S.Find(TEXT("sound_dist")));
		if (Dist.Num() >= 2)
		{
			C.Distance = FVector2D(FMath::Min(Dist[0], Dist[1]), FMath::Max(Dist[0], Dist[1]));
		}
		C.Distance.X = Number(S, TEXT("min_distance"), static_cast<float>(C.Distance.X));
		C.Distance.Y = Number(S, TEXT("max_distance"), static_cast<float>(C.Distance.Y));

		// Periods: Call of Pripyat period0..3 (ms); older sound_period in seconds, 4 or 2 values.
		const TArray<float> P = Numbers(S.Find(TEXT("sound_period")));
		if (P.Num() >= 4)
		{
			C.Period = FIntVector4(int32(P[0] * 1000), int32(P[1] * 1000), int32(P[2] * 1000), int32(P[3] * 1000));
		}
		else if (P.Num() >= 2)
		{
			C.Period = FIntVector4(int32(P[0] * 1000), int32(P[1] * 1000), int32(P[0] * 1000), int32(P[1] * 1000));
		}
		if (S.Contains(TEXT("period0")))
		{
			C.Period = FIntVector4(int32(Number(S, TEXT("period0"), 0)), int32(Number(S, TEXT("period1"), 0)),
				int32(Number(S, TEXT("period2"), 0)), int32(Number(S, TEXT("period3"), 0)));
		}
		return C.Sounds.Num() > 0;
	};

	TMap<FString, FString> Section;
	if (!Resolve(Ambient, Section))
	{
		return Channels;
	}
	const FString* List = Section.Find(TEXT("sound_channels"));
	if (!List)
	{
		List = Section.Find(TEXT("snd_channels"));
	}
	if (List)
	{
		TArray<FString> Names;
		List->ParseIntoArray(Names, TEXT(","), true);
		for (FString Name : Names)
		{
			Name.TrimStartAndEndInline();
			TMap<FString, FString> ChannelSection;
			FNoolithAmbientChannel Channel;
			if (Resolve(Name, ChannelSection) && ReadChannel(ChannelSection, Channel))
			{
				Channels.Add(MoveTemp(Channel));
			}
		}
	}
	else
	{
		// Shadow of Chernobyl: the ambient section is itself the channel.
		FNoolithAmbientChannel Channel;
		if (ReadChannel(Section, Channel))
		{
			Channels.Add(MoveTemp(Channel));
		}
	}
	return Channels;
}

// ---- Console ------------------------------------------------------------------------------------

static FAutoConsoleCommandWithWorldAndArgs GNoolithTime(
	TEXT("noolith.Time"),
	TEXT("noolith.Time [hh:mm] - show or set the game time of day, e.g. noolith.Time 21:30."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(World);
		if (!Environment)
		{
			UE_LOG(LogNoolith, Warning, TEXT("noolith.Time needs a running game (Play)."));
			return;
		}
		if (Args.Num() > 0)
		{
			const float Seconds = ParseTime(Args[0].Contains(TEXT(":")) ? Args[0] : Args[0] + TEXT(":00"));
			if (Seconds < 0.0f)
			{
				UE_LOG(LogNoolith, Warning, TEXT("Usage: noolith.Time hh:mm"));
				return;
			}
			Environment->SetTimeOfDay(Seconds);
		}
		UE_LOG(LogNoolith, Display, TEXT("Noolith: time %s"), *Environment->Describe());
	}));

static FAutoConsoleCommandWithWorldAndArgs GNoolithWeather(
	TEXT("noolith.Weather"),
	TEXT("noolith.Weather [name] - switch weather, or list the game's weathers (e.g. default, rain in Shadow of Chernobyl; default_clear, default_rain in Call of Pripyat)."),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		UNoolithEnvironmentSubsystem* Environment = UNoolithEnvironmentSubsystem::Get(World);
		if (!Environment)
		{
			UE_LOG(LogNoolith, Warning, TEXT("noolith.Weather needs a running game (Play)."));
			return;
		}
		if (Args.Num() == 0 || !Environment->SetWeather(Args[0]))
		{
			if (Args.Num() > 0)
			{
				UE_LOG(LogNoolith, Warning, TEXT("Noolith: no weather '%s'."), *Args[0]);
			}
			UE_LOG(LogNoolith, Display, TEXT("Noolith: weathers: %s (current: %s)"), *FString::Join(Environment->GetWeatherNamesForConsole(), TEXT(", ")), *Environment->GetWeatherName());
		}
	}));
