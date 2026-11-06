#include "NoolithServerEntities.h"

FString FNoolithStateReader::StringZ()
{
	const int64 Start = Pos;
	while (Pos < Size && Data[Pos] != 0)
	{
		++Pos;
	}
	if (Pos >= Size)
	{
		bOk = false;
		return FString();
	}
	const FUTF8ToTCHAR Text(reinterpret_cast<const ANSICHAR*>(Data + Start), static_cast<int32>(Pos - Start));
	++Pos;
	return FString(Text.Length(), Text.Get());
}

void FNoolithStateReader::Skip(int64 Bytes)
{
	if (Pos + Bytes > Size)
	{
		bOk = false;
		Pos = Size;
		return;
	}
	Pos += Bytes;
}

FLinearColor FNoolithHangingLampState::LightColor() const
{
	// Fcolor::set(u32) then mul_rgb(brightness) (CHangingLamp::net_Spawn).
	const float R = ((Color >> 16) & 0xFF) / 255.0f;
	const float G = ((Color >> 8) & 0xFF) / 255.0f;
	const float B = (Color & 0xFF) / 255.0f;
	return FLinearColor(R * Brightness, G * Brightness, B * Brightness);
}

bool NoolithReadALifeObjectState(FNoolithStateReader& R, uint16 Version, FNoolithALifeObjectState& Out)
{
	// CSE_ALifeObject::STATE_Read (xrServer_Objects_ALife.cpp)
	if (Version >= 1)
	{
		if (Version > 24)
		{
			if (Version < 83)
			{
				R.Get<float>(); // spawn probability
			}
		}
		else
		{
			R.Get<uint8>();
		}
		if (Version < 83)
		{
			R.Get<uint32>();
		}
		if (Version < 4)
		{
			R.Get<uint16>();
		}
		Out.GraphId = R.Get<uint16>();
		Out.Distance = R.Get<float>();
	}
	if (Version >= 4)
	{
		R.Get<uint32>(); // direct control
	}
	if (Version >= 8)
	{
		Out.NodeId = R.Get<uint32>();
	}
	if (Version > 22 && Version <= 79)
	{
		R.Get<uint16>(); // spawn id
	}
	if (Version > 23 && Version < 84)
	{
		R.StringZ(); // spawn control
	}
	if (Version > 49)
	{
		Out.Flags = R.Get<uint32>();
	}
	if (Version > 57)
	{
		Out.CustomData = R.StringZ();
	}
	if (Version > 61)
	{
		Out.StoryId = R.Get<uint32>();
	}
	if (Version > 111)
	{
		Out.SpawnStoryId = R.Get<uint32>();
	}
	return R.bOk;
}

namespace NoolithServerEntitiesDetail
{
	/** CSE_Visual::visual_read */
	FString ReadVisual(FNoolithStateReader& R, uint16 Version)
	{
		FString Visual = R.StringZ();
		if (Version > 103)
		{
			R.Get<uint8>(); // flags
		}
		return Visual;
	}

	/** CSE_PHSkeleton::STATE_Read: false if it holds saved bone positions (not read yet). */
	bool ReadSkeleton(FNoolithStateReader& R, FString& StartupAnimation, uint8& Flags)
	{
		StartupAnimation = R.StringZ();
		Flags = R.Get<uint8>();
		R.Get<uint16>(); // source id
		return R.bOk && (Flags & FNoolithPhysicObjectState::SavedData) == 0;
	}
}

bool NoolithReadPhysicObjectState(const uint8* State, int64 Size, uint16 Version, FNoolithPhysicObjectState& Out)
{
	using namespace NoolithServerEntitiesDetail;
	FNoolithStateReader R(State, Size);

	// CSE_ALifeObjectPhysic::STATE_Read
	if (Version >= 14)
	{
		// CSE_ALifeDynamicObjectVisual (or, before version 16, CSE_ALifeObject), then the visual:
		// in every version the object's data and the visual once.
		NoolithReadALifeObjectState(R, Version, Out.Object);
		Out.Visual = ReadVisual(R, Version);
	}
	if (Version >= 64 && !ReadSkeleton(R, Out.StartupAnimation, Out.SkeletonFlags))
	{
		return false;
	}
	Out.Type = R.Get<uint32>();
	Out.Mass = R.Get<float>();
	if (Version > 9)
	{
		Out.FixedBones = R.StringZ();
	}
	if (Version < 65 && Version > 28)
	{
		Out.StartupAnimation = R.StringZ();
	}
	if (Version < 64)
	{
		if (Version > 39)
		{
			Out.SkeletonFlags = R.Get<uint8>();
		}
		if (Version > 56)
		{
			R.Get<uint16>(); // source id
		}
	}
	return R.bOk && Out.Type <= FNoolithPhysicObjectState::Skeleton;
}

bool NoolithReadHangingLampState(const uint8* State, int64 Size, uint16 Version, FNoolithHangingLampState& Out)
{
	using namespace NoolithServerEntitiesDetail;
	FNoolithStateReader R(State, Size);

	// CSE_ALifeObjectHangingLamp::STATE_Read
	if (Version > 20)
	{
		NoolithReadALifeObjectState(R, Version, Out.Object);
		if (Version > 31)
		{
			Out.Visual = ReadVisual(R, Version);
		}
	}
	if (Version >= 69 && !ReadSkeleton(R, Out.StartupAnimation, Out.SkeletonFlags))
	{
		return false;
	}
	if (Version < 32)
	{
		Out.Visual = ReadVisual(R, Version);
	}
	if (Version < 49)
	{
		return false; // the earliest builds' layout: not needed for the released games
	}
	Out.Color = R.Get<uint32>();
	Out.Brightness = R.Get<float>();
	Out.ColorAnimator = R.StringZ();
	Out.Range = R.Get<float>();
	Out.Flags = R.Get<uint16>();
	Out.StartupAnimation = R.StringZ();
	Out.FixedBones = R.StringZ();
	Out.Health = R.Get<float>();
	if (Version > 55)
	{
		Out.VirtualSize = R.Get<float>();
		Out.AmbientRadius = R.Get<float>();
		Out.AmbientPower = R.Get<float>();
		Out.AmbientTexture = R.StringZ();
		Out.LightTexture = R.StringZ();
		Out.LightMainBone = R.StringZ();
		Out.SpotConeAngle = R.Get<float>();
		Out.GlowTexture = R.StringZ();
		Out.GlowRadius = R.Get<float>();
	}
	Out.LightAmbientBone = Version > 96 ? R.StringZ() : Out.LightMainBone;
	if (Version > 118)
	{
		Out.VolumetricQuality = R.Get<float>();
		Out.VolumetricIntensity = R.Get<float>();
		Out.VolumetricDistance = R.Get<float>();
	}
	return R.bOk;
}

ENoolithEntityKind NoolithEntityKind(const FString& ClassName)
{
	const FString Name = ClassName.TrimStartAndEnd().ToUpper();
	if (Name == TEXT("O_PHYSIC") || Name == TEXT("P_DSTRBL") || Name == TEXT("O_PHYS_S") || Name == TEXT("O_DSTR_S"))
	{
		return ENoolithEntityKind::PhysicObject;
	}
	if (Name == TEXT("O_HLAMP") || Name == TEXT("SO_HLAMP"))
	{
		return ENoolithEntityKind::HangingLamp;
	}
	return ENoolithEntityKind::Other;
}
