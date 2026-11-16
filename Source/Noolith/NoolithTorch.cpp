#include "NoolithTorch.h"
#include "NoolithPopulation.h"

#include "noolith.h"

#include "Dom/JsonObject.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

#include <cstdlib>
#include <memory>
#include <string>

namespace NoolithTorchConfig
{
	constexpr const char* Definition = "torch_definition"; // TORCH_DEFINITION

	/** A line of the definition, if it has a value. */
	bool Read(const NoolithIni* Def, const std::string& Key, std::string& Out)
	{
		NoolithStr Value;
		if (!noolith_ini_read_string(Def, noolith_str(Definition), noolith_str(Key), &Value))
		{
			return false;
		}
		Out.assign(Value.data, Value.size);
		return true;
	}

	/** The *_r2 value if there is one (the DX9+ renderers), otherwise the plain one. */
	bool R2(const NoolithIni* Def, const char* Key, std::string& Out)
	{
		return Read(Def, std::string(Key) + "_r2", Out) || Read(Def, Key, Out);
	}

	/** r_fcolor: "r,g,b[,a]". */
	bool Colour(const std::string& Value, FLinearColor& Out)
	{
		TArray<FString> Parts;
		if (FString(UTF8_TO_TCHAR(Value.c_str())).ParseIntoArray(Parts, TEXT(","), true) < 3)
		{
			return false;
		}
		Out = FLinearColor(FCString::Atof(*Parts[0]), FCString::Atof(*Parts[1]), FCString::Atof(*Parts[2]));
		return true;
	}
}

bool NoolithLoadTorchDef(const FString& DataDir, FNoolithTorchDef& Out)
{
	// [device_torch] of the game's settings (pSettings: system.ltx with the item configs).
	const TSharedPtr<const FNoolithGameConfig> Settings = FNoolithGameConfig::Get(DataDir);
	FString Value;
	if (!Settings)
	{
		return false;
	}
	if (Settings->Value(TEXT("device_torch"), TEXT("snd_turn_on"), Value))
	{
		Out.SoundOn = Value;
	}
	if (Settings->Value(TEXT("device_torch"), TEXT("snd_turn_off"), Value))
	{
		Out.SoundOff = Value;
	}
	FString Visual;
	if (!Settings->Value(TEXT("device_torch"), TEXT("visual"), Visual))
	{
		return false;
	}

	// The model's user data, from the converted models' index.
	FString Model = Visual.ToLower().Replace(TEXT("\\"), TEXT("/"));
	if (Model.EndsWith(TEXT(".ogf")))
	{
		Model.LeftChopInline(4);
	}
	FString Json;
	TSharedPtr<FJsonObject> Root;
	if (!FFileHelper::LoadFileToString(Json, *FPaths::Combine(DataDir, TEXT("models.json"))) ||
		!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Json), Root) || !Root.IsValid())
	{
		return false;
	}
	const TSharedPtr<FJsonObject>* Models = nullptr;
	const TSharedPtr<FJsonObject>* Entry = nullptr;
	FString UserData;
	if (!Root->TryGetObjectField(TEXT("models"), Models) || !(*Models)->TryGetObjectField(TEXT("meshes/") + Model, Entry) ||
		!(*Entry)->TryGetStringField(TEXT("userData"), UserData))
	{
		return false;
	}
	// The model's user data is an ini of its own (CKinematics::LL_UserData), whose #includes (e.g.
	// "models\objects\light_night.ltx") are relative to the config folder.
	const FTCHARToUTF8 Text(*UserData);
	const FTCHARToUTF8 Folder(*Settings->ConfigDir);
	const std::unique_ptr<NoolithIni, decltype(&noolith_ini_free)> Def(
		noolith_ini_parse(NoolithStr{Text.Get(), static_cast<size_t>(Text.Length())}, NoolithStr{Folder.Get(), static_cast<size_t>(Folder.Length())}, nullptr),
		&noolith_ini_free);
	if (!Def || !noolith_ini_section_exist(Def.get(), noolith_str(NoolithTorchConfig::Definition)))
	{
		return false;
	}

	std::string Value;
	if (NoolithTorchConfig::R2(Def.get(), "color", Value))
	{
		NoolithTorchConfig::Colour(Value, Out.Color);
	}
	if (NoolithTorchConfig::R2(Def.get(), "omni_color", Value))
	{
		NoolithTorchConfig::Colour(Value, Out.OmniColor);
	}
	if (NoolithTorchConfig::R2(Def.get(), "range", Value))
	{
		Out.Range = static_cast<float>(std::atof(Value.c_str())) * 100.0f;
	}
	if (NoolithTorchConfig::R2(Def.get(), "omni_range", Value))
	{
		Out.OmniRange = static_cast<float>(std::atof(Value.c_str())) * 100.0f;
	}
	if (NoolithTorchConfig::Read(Def.get(), "spot_angle", Value))
	{
		Out.SpotAngle = static_cast<float>(std::atof(Value.c_str()));
	}
	if (NoolithTorchConfig::Read(Def.get(), "spot_texture", Value))
	{
		Out.SpotTexture = UTF8_TO_TCHAR(Value.c_str());
	}
	return true;
}
