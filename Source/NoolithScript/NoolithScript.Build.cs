using System.IO;
using UnrealBuildTool;

// Noolith's script engine, the counterpart of X-Ray's xrScriptEngine: LuaJIT and luabind (the same
// OpenXRay forks, Source/ThirdParty) running the game's own scripts (gamedata\scripts\*.script) the
// way X-Ray does. Private/Core is the engine itself in plain C++ (no Unreal types), the port of
// OpenXRay's script engine and of the engine's script exports; NoolithScriptEngine is its Unreal side.
public class NoolithScript : ModuleRules
{
	public NoolithScript(ReadOnlyTargetRules Target) : base(Target)
	{
		// The core and luabind are standard C++ with their own includes; each file on its own.
		PCHUsage = PCHUsageMode.NoPCHs;
		bUseUnity = false;

		// luabind reports Lua and binding errors with C++ exceptions and finds classes with RTTI.
		bEnableExceptions = true;
		bUseRTTI = true;

		PublicDependencyModuleNames.Add("Core");
		// The game core in Rust through its C interface (noolith.h): FNoolithScriptEngine runs the
		// scripts and the player's game on it. Public: its header hands out the interface's shots,
		// hits and hands.
		PublicDependencyModuleNames.Add("NoolithFfi");
		// The C++ core (Private/Core, on NoolithData) is still compiled here until it is removed;
		// nothing calls it any more.
		PrivateDependencyModuleNames.Add("NoolithData");

		string ThirdParty = Path.GetFullPath(Path.Combine(ModuleDirectory, "..", "ThirdParty"));
		string LuaJit = Path.Combine(ThirdParty, "LuaJIT");
		PublicIncludePaths.Add(Path.Combine(LuaJit, "src"));
		PrivateIncludePaths.Add(Path.Combine(ThirdParty, "luabind"));

		// LuaJIT's interpreter (lj_vm), made from vm_x64.dasc by LuaJIT's buildvm. The rest of
		// LuaJIT is compiled here from its sources (Private/NoolithLuaJit.c), luabind from its
		// sources too (Private/Luabind).
		if (Target.Platform == UnrealTargetPlatform.Win64)
		{
			PublicAdditionalLibraries.Add(Path.Combine(LuaJit, "lib", "Win64", "lj_vm.lib"));
		}
	}
}
