using System.IO;
using UnrealBuildTool;

// The converter library (Converter/NoolithData) built as an Unreal module, so the game and the
// editor can convert the player's S.T.A.L.K.E.R. installs themselves, with no external tool.
// The same sources also build the optional command-line NoolithConverter via CMake.
public class NoolithData : ModuleRules
{
	public NoolithData(ReadOnlyTargetRules Target) : base(Target)
	{
		// Plain C++17/20 code with no Unreal headers: no PCH, no unity (each source has its own
		// anonymous-namespace helpers), exceptions on (the library reports errors with exceptions).
		PCHUsage = PCHUsageMode.NoPCHs;
		bUseUnity = false;
		bEnableExceptions = true;

		PublicDependencyModuleNames.Add("Core");

		string LibraryRoot = Path.GetFullPath(Path.Combine(ModuleDirectory, "..", "..", "Converter", "NoolithData"));
		PublicIncludePaths.Add(Path.Combine(LibraryRoot, "include"));

		if (Target.Platform == UnrealTargetPlatform.Win64)
		{
			PublicSystemLibraries.Add("advapi32.lib");
		}
	}
}
