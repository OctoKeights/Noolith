#pragma once

#include "CoreMinimal.h"
#include "Misc/PackageName.h"
#include "Misc/Paths.h"

/**
 * Where the editor's noolith.ImportNanite writes imported level meshes, shared with the level
 * loader that uses them. /Game/Converted is git-ignored: it holds assets made from the player's
 * game data and is never committed or shipped.
 */
namespace NoolithImportedAssets
{
	/** "/Game/Converted/cop_original/levels/zaton/cell_3_m2" for mesh file "cell_3_-2.nmesh". */
	inline FString LevelMeshPackage(const FString& Game, const FString& Level, const FString& MeshFile)
	{
		FString Name = FPaths::GetBaseFilename(MeshFile);
		Name.ReplaceInline(TEXT("-"), TEXT("m"));
		for (TCHAR& Ch : Name)
		{
			if (!FChar::IsAlnum(Ch) && Ch != TEXT('_'))
			{
				Ch = TEXT('_');
			}
		}
		return FString::Printf(TEXT("/Game/Converted/%s/levels/%s/%s"), *Game.ToLower(), *Level.ToLower(), *Name);
	}

	/** Object path for LoadObject: "<package>.<name>". */
	inline FString ObjectPath(const FString& PackageName)
	{
		return PackageName + TEXT(".") + FPackageName::GetShortName(PackageName);
	}
}
