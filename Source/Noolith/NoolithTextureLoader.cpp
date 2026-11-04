#include "NoolithTextureLoader.h"
#include "Noolith.h"

#include "Engine/Texture2D.h"
#include "Engine/TextureCube.h"
#include "Misc/FileHelper.h"
#include "HAL/IConsoleManager.h"
#include "Misc/Paths.h"
#include "TextureResource.h"

static TAutoConsoleVariable<int32> CVarNoolithTextureMaxSize(
	TEXT("noolith.TextureMaxSize"),
	0,
	TEXT("Largest texture size to load (e.g. 2048); bigger textures load from a smaller mip to save video memory. 0 = no limit. ")
	TEXT("Applies to textures loaded afterwards (noolith.ClearCache, then load the level again)."));

namespace NoolithNtex
{
	constexpr uint32 Magic = 0x5845544E; // "NTEX"
	constexpr uint32 Version = 1;

	enum class EFormat : uint32
	{
		BC1 = 1, BC2 = 2, BC3 = 3, BC4 = 4, BC5 = 5, BC7 = 6, BGRA8 = 7, RGBA8 = 8, G8 = 9, RGBA16F = 10,
	};

	enum class EKind : uint32
	{
		Texture2D = 0, Cube = 1, Volume = 2,
	};

	enum EFlags : uint32
	{
		FlagSrgb = 1u << 0,
		FlagHasAlpha = 1u << 1,
	};

#pragma pack(push, 1)
	struct FHeader
	{
		uint32 Magic;
		uint32 Version;
		uint32 Format;
		uint32 Kind;
		uint32 Width;
		uint32 Height;
		uint32 Depth;
		uint32 Faces;
		uint32 MipCount;
		uint32 Flags;
		uint32 Role;
		uint32 Reserved[5];
	};

	struct FMip
	{
		uint32 Width;
		uint32 Height;
		uint32 Depth;
		uint32 Reserved;
		uint64 DataSize;
	};
#pragma pack(pop)

	static_assert(sizeof(FHeader) == 64, "FHeader must match NtexHeader");
	static_assert(sizeof(FMip) == 24, "FMip must match NtexMip");

	static EPixelFormat ToPixelFormat(uint32 Format)
	{
		switch (static_cast<EFormat>(Format))
		{
		case EFormat::BC1: return PF_DXT1;
		case EFormat::BC2: return PF_DXT3;
		case EFormat::BC3: return PF_DXT5;
		case EFormat::BC4: return PF_BC4;
		case EFormat::BC5: return PF_BC5;
		case EFormat::BC7: return PF_BC7;
		case EFormat::BGRA8: return PF_B8G8R8A8;
		case EFormat::RGBA8: return PF_R8G8B8A8;
		case EFormat::G8: return PF_G8;
		case EFormat::RGBA16F: return PF_FloatRGBA;
		default: return PF_Unknown;
		}
	}

	static bool IsBlockCompressed(EPixelFormat Format)
	{
		return Format == PF_DXT1 || Format == PF_DXT3 || Format == PF_DXT5 || Format == PF_BC4 || Format == PF_BC5 || Format == PF_BC7;
	}
}

UTexture* FNoolithTextureLoader::LoadFromFile(const FString& FilePath, FString& OutError, UObject* Outer)
{
	TArray64<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *FilePath))
	{
		OutError = FString::Printf(TEXT("cannot read %s"), *FilePath);
		return nullptr;
	}
	return LoadFromMemory(Bytes.GetData(), Bytes.Num(), FPaths::GetBaseFilename(FilePath), OutError, Outer);
}

UTexture* FNoolithTextureLoader::LoadFromMemory(const uint8* Data, int64 Size, const FString& DebugName, FString& OutError, UObject* Outer)
{
	using namespace NoolithNtex;

	if (Size < static_cast<int64>(sizeof(FHeader)))
	{
		OutError = TEXT("file too small");
		return nullptr;
	}

	FHeader Header;
	FMemory::Memcpy(&Header, Data, sizeof(Header));
	if (Header.Magic != Magic)
	{
		OutError = TEXT("not a .ntex file");
		return nullptr;
	}
	if (Header.Version != Version)
	{
		OutError = FString::Printf(TEXT("unsupported .ntex version %u (expected %u); reconvert the game data"), Header.Version, Version);
		return nullptr;
	}

	const EPixelFormat PixelFormat = ToPixelFormat(Header.Format);
	if (PixelFormat == PF_Unknown || !GPixelFormats[PixelFormat].Supported)
	{
		OutError = FString::Printf(TEXT("pixel format %u is not supported on this platform"), Header.Format);
		return nullptr;
	}

	const bool bCube = static_cast<EKind>(Header.Kind) == EKind::Cube;
	if (!bCube && static_cast<EKind>(Header.Kind) != EKind::Texture2D)
	{
		// Volume textures (water) come in a later step.
		OutError = FString::Printf(TEXT("texture kind %u (volume) is not supported yet"), Header.Kind);
		return nullptr;
	}
	if (bCube && Header.Faces != 6)
	{
		OutError = FString::Printf(TEXT("cube map with %u faces"), Header.Faces);
		return nullptr;
	}

	if (Header.Width == 0 || Header.Height == 0 || Header.MipCount == 0 || Header.MipCount > 16)
	{
		OutError = TEXT("bad dimensions or mip count");
		return nullptr;
	}
	if (IsBlockCompressed(PixelFormat) && (Header.Width % 4 != 0 || Header.Height % 4 != 0))
	{
		OutError = FString::Printf(TEXT("block-compressed texture size %ux%u is not a multiple of 4"), Header.Width, Header.Height);
		return nullptr;
	}

	const int64 MipTableSize = static_cast<int64>(Header.MipCount) * sizeof(FMip);
	if (Size < static_cast<int64>(sizeof(FHeader)) + MipTableSize)
	{
		OutError = TEXT("truncated mip table");
		return nullptr;
	}
	const FMip* Mips = reinterpret_cast<const FMip*>(Data + sizeof(FHeader));

	int64 Offset = sizeof(FHeader) + MipTableSize;
	for (uint32 MipIndex = 0; MipIndex < Header.MipCount; ++MipIndex)
	{
		Offset += static_cast<int64>(Mips[MipIndex].DataSize);
	}
	if (Offset > Size)
	{
		OutError = TEXT("truncated pixel data");
		return nullptr;
	}

	// Object names can't contain characters such as '#' (used by lightmaps), so sanitise.
	FString ObjectName = TEXT("NoolithTex_") + DebugName;
	for (TCHAR& Ch : ObjectName)
	{
		if (!FChar::IsAlnum(Ch) && Ch != TEXT('_'))
		{
			Ch = TEXT('_');
		}
	}
	UObject* const OuterObject = Outer ? Outer : GetTransientPackage();

	FTexturePlatformData* PlatformData = new FTexturePlatformData();
	PlatformData->SizeX = Header.Width;
	PlatformData->SizeY = Header.Height;
	PlatformData->PixelFormat = PixelFormat;
	// Cube maps: 6 slices, each mip holding the six faces back to back (+X, -X, +Y, -Y, +Z, -Z, as
	// in DDS and in Unreal), which is how the converter writes them.
	PlatformData->SetNumSlices(bCube ? 6 : 1);
	PlatformData->SetIsCubemap(bCube);

	// Optional memory cap (noolith.TextureMaxSize): drop the largest mips, which the full-resolution
	// (and 2x upscaled) textures need most of the memory for.
	const uint8* Source = Data + sizeof(FHeader) + MipTableSize;
	uint32 FirstMip = 0;
	const int32 MaxSize = CVarNoolithTextureMaxSize.GetValueOnAnyThread();
	if (MaxSize > 0)
	{
		while (FirstMip + 1 < Header.MipCount && FMath::Max(Mips[FirstMip].Width, Mips[FirstMip].Height) > static_cast<uint32>(MaxSize) &&
			(!IsBlockCompressed(PixelFormat) || (Mips[FirstMip + 1].Width % 4 == 0 && Mips[FirstMip + 1].Height % 4 == 0)))
		{
			Source += Mips[FirstMip].DataSize;
			++FirstMip;
		}
	}
	PlatformData->SizeX = Mips[FirstMip].Width;
	PlatformData->SizeY = Mips[FirstMip].Height;
	for (uint32 MipIndex = FirstMip; MipIndex < Header.MipCount; ++MipIndex)
	{
		const FMip& Mip = Mips[MipIndex];
		FTexture2DMipMap* Dest = new FTexture2DMipMap(Mip.Width, Mip.Height, 1);
		PlatformData->Mips.Add(Dest);

		Dest->BulkData.Lock(LOCK_READ_WRITE);
		void* Pixels = Dest->BulkData.Realloc(static_cast<int64>(Mip.DataSize));
		FMemory::Memcpy(Pixels, Source, Mip.DataSize);
		Dest->BulkData.Unlock();

		Source += Mip.DataSize;
	}

	const bool bSrgb = (Header.Flags & FlagSrgb) != 0;
	if (bCube)
	{
		UTextureCube* Cube = NewObject<UTextureCube>(OuterObject,
			MakeUniqueObjectName(OuterObject, UTextureCube::StaticClass(), FName(*ObjectName)), RF_Transient);
		Cube->SetPlatformData(PlatformData);
		Cube->SRGB = bSrgb;
		Cube->CompressionSettings = TC_Default;
		Cube->LODGroup = TEXTUREGROUP_Skybox;
		Cube->NeverStream = true;
		Cube->UpdateResource();
		return Cube;
	}

	UTexture2D* Texture = NewObject<UTexture2D>(OuterObject,
		MakeUniqueObjectName(OuterObject, UTexture2D::StaticClass(), FName(*ObjectName)), RF_Transient);
	Texture->SetPlatformData(PlatformData);
	Texture->SRGB = bSrgb;
	Texture->CompressionSettings = bSrgb ? TC_Default : TC_Masks;
	Texture->LODGroup = TEXTUREGROUP_World;
	Texture->NeverStream = true;
	Texture->UpdateResource();

	return Texture;
}
