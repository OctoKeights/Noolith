using System.IO;
using UnrealBuildTool;

// Noolith's graphics card work (global compute shaders in <Project>/Shaders). A module of its own
// because global shaders must be registered early (LoadingPhase PostConfigInit in Noolith.uproject).
public class NoolithGpu : ModuleRules
{
	public NoolithGpu(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;

		PublicDependencyModuleNames.AddRange(new string[] { "Core" });
		PrivateDependencyModuleNames.AddRange(new string[] { "CoreUObject", "Engine", "RenderCore", "RHI" });

		// The game core's C interface for its types (the jobs and frames the Noolith module hands
		// over): only the header, as this module calls none of the core's functions.
		PublicIncludePaths.Add(Path.GetFullPath(Path.Combine(ModuleDirectory, "..", "..", "Rust", "noolith-ffi", "include")));
	}
}
