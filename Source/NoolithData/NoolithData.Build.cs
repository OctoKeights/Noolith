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
		// anonymous-namespace helpers), exceptions on (the library reports errors with exceptions)
		// and RTTI on (the UI tells inventory cells and windows apart with dynamic_cast).
		PCHUsage = PCHUsageMode.NoPCHs;
		bUseUnity = false;
		bEnableExceptions = true;
		bUseRTTI = true;

		PublicDependencyModuleNames.Add("Core");

		string LibraryRoot = Path.GetFullPath(Path.Combine(ModuleDirectory, "..", "..", "Converter", "NoolithData"));
		PublicIncludePaths.Add(Path.Combine(LibraryRoot, "include"));

		if (Target.Platform == UnrealTargetPlatform.Win64)
		{
			PublicSystemLibraries.Add("advapi32.lib");

			// Videos (.ogm): libtheora's decoder and libogg (Source/ThirdParty/Theora), static
			// libraries built with the dynamic C runtime, as Unreal is.
			string Theora = Path.GetFullPath(Path.Combine(ModuleDirectory, "..", "ThirdParty", "Theora"));
			PrivateIncludePaths.Add(Path.Combine(Theora, "include"));
			PublicAdditionalLibraries.Add(Path.Combine(Theora, "lib", "Win64", "libtheora_static.lib"));
			PublicAdditionalLibraries.Add(Path.Combine(Theora, "lib", "Win64", "libogg_static.lib"));
			PrivateDefinitions.Add("NOOLITH_WITH_THEORA=1");
		}
	}
}
