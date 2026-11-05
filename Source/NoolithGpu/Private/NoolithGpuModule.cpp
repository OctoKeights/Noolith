#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"
#include "ShaderCore.h"

class FNoolithGpuModule : public IModuleInterface
{
public:
	virtual void StartupModule() override
	{
		// "/Noolith/..." in shader code is <Project>/Shaders.
		const FString Dir = FPaths::ConvertRelativePathToFull(FPaths::Combine(FPaths::ProjectDir(), TEXT("Shaders")));
		if (!AllShaderSourceDirectoryMappings().Contains(TEXT("/Noolith")))
		{
			AddShaderSourceDirectoryMapping(TEXT("/Noolith"), Dir);
		}
	}
};

IMPLEMENT_MODULE(FNoolithGpuModule, NoolithGpu);
