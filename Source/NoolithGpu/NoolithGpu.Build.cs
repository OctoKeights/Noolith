using UnrealBuildTool;

// Noolith's graphics card work (global compute shaders in <Project>/Shaders). A module of its own
// because global shaders must be registered early (LoadingPhase PostConfigInit in Noolith.uproject).
public class NoolithGpu : ModuleRules
{
	public NoolithGpu(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;

		PublicDependencyModuleNames.AddRange(new string[] { "Core", "NoolithData" });
		PrivateDependencyModuleNames.AddRange(new string[] { "CoreUObject", "Engine", "RenderCore", "RHI" });
	}
}
