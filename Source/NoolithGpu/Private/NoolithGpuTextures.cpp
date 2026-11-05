#include "NoolithGpu.h"

#include "Async/Async.h"
#include "DataDrivenShaderPlatformInfo.h"
#include "GlobalShader.h"
#include "HAL/Event.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformProcess.h"
#include "Misc/App.h"
#include "Misc/ScopeLock.h"
#include "RHIGPUReadback.h"
#include "RenderGraphBuilder.h"
#include "RenderGraphUtils.h"
#include "RenderingThread.h"
#include "ShaderParameterStruct.h"

static TAutoConsoleVariable<int32> CVarNoolithGpuTextures(
	TEXT("noolith.GpuTextures"), 1,
	TEXT("Upscale, sharpen and compress textures on the graphics card while converting (0 = on the CPU)."));

namespace NoolithGpuTextures
{
	static bool ShouldCompile(const FGlobalShaderPermutationParameters& Parameters)
	{
		return IsFeatureLevelSupported(Parameters.Platform, ERHIFeatureLevel::SM5);
	}

	class FUpscaleCS : public FGlobalShader
	{
	public:
		DECLARE_GLOBAL_SHADER(FUpscaleCS);
		SHADER_USE_PARAMETER_STRUCT(FUpscaleCS, FGlobalShader);
		BEGIN_SHADER_PARAMETER_STRUCT(FParameters, )
			SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<uint>, SrcPixels)
			SHADER_PARAMETER(FUintVector2, SrcSize)
			SHADER_PARAMETER(uint32, Scale)
			SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<float4>, Dst)
		END_SHADER_PARAMETER_STRUCT()
		static bool ShouldCompilePermutation(const FGlobalShaderPermutationParameters& Parameters) { return ShouldCompile(Parameters); }
	};
	IMPLEMENT_GLOBAL_SHADER(FUpscaleCS, "/Noolith/NoolithTextures.usf", "UpscaleCS", SF_Compute);

	class FSharpenCS : public FGlobalShader
	{
	public:
		DECLARE_GLOBAL_SHADER(FSharpenCS);
		SHADER_USE_PARAMETER_STRUCT(FSharpenCS, FGlobalShader);
		BEGIN_SHADER_PARAMETER_STRUCT(FParameters, )
			SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<float4>, Src)
			SHADER_PARAMETER(FUintVector2, Size)
			SHADER_PARAMETER(float, Amount)
			SHADER_PARAMETER(float, Contrast)
			SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<float4>, Dst)
		END_SHADER_PARAMETER_STRUCT()
		static bool ShouldCompilePermutation(const FGlobalShaderPermutationParameters& Parameters) { return ShouldCompile(Parameters); }
	};
	IMPLEMENT_GLOBAL_SHADER(FSharpenCS, "/Noolith/NoolithTextures.usf", "SharpenCS", SF_Compute);

	class FDownsampleCS : public FGlobalShader
	{
	public:
		DECLARE_GLOBAL_SHADER(FDownsampleCS);
		SHADER_USE_PARAMETER_STRUCT(FDownsampleCS, FGlobalShader);
		BEGIN_SHADER_PARAMETER_STRUCT(FParameters, )
			SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<float4>, Src)
			SHADER_PARAMETER(FUintVector2, Size)
			SHADER_PARAMETER(FUintVector2, DstSize)
			SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<float4>, Dst)
		END_SHADER_PARAMETER_STRUCT()
		static bool ShouldCompilePermutation(const FGlobalShaderPermutationParameters& Parameters) { return ShouldCompile(Parameters); }
	};
	IMPLEMENT_GLOBAL_SHADER(FDownsampleCS, "/Noolith/NoolithTextures.usf", "DownsampleCS", SF_Compute);

	class FCompressCS : public FGlobalShader
	{
	public:
		DECLARE_GLOBAL_SHADER(FCompressCS);
		SHADER_USE_PARAMETER_STRUCT(FCompressCS, FGlobalShader);
		BEGIN_SHADER_PARAMETER_STRUCT(FParameters, )
			SHADER_PARAMETER_RDG_BUFFER_SRV(StructuredBuffer<float4>, Src)
			SHADER_PARAMETER(FUintVector2, Size)
			SHADER_PARAMETER(uint32, Format)
			SHADER_PARAMETER(uint32, WordOffset)
			SHADER_PARAMETER_RDG_BUFFER_UAV(RWStructuredBuffer<uint>, Out)
		END_SHADER_PARAMETER_STRUCT()
		static bool ShouldCompilePermutation(const FGlobalShaderPermutationParameters& Parameters) { return ShouldCompile(Parameters); }
	};
	IMPLEMENT_GLOBAL_SHADER(FCompressCS, "/Noolith/NoolithTextures.usf", "CompressCS", SF_Compute);

	struct FMipInfo
	{
		uint32 Width, Height, WordOffset, Words;
	};

	/** Runs the whole job on the render thread; fills Result. */
	static bool Run(FRHICommandListImmediate& RHICmdList, const noolith::GpuTextureJob& Job, noolith::GpuTextureResult& Result)
	{
		FGlobalShaderMap* ShaderMap = GetGlobalShaderMap(GMaxRHIFeatureLevel);
		if (!ShaderMap)
		{
			return false;
		}
		const uint32 Format = static_cast<uint32>(Job.format);
		const uint32 BlockWords = (Job.format == noolith::PixelFormat::BC1 || Job.format == noolith::PixelFormat::BC4) ? 2 : 4;
		const uint32 TopW = Job.width * Job.scale, TopH = Job.height * Job.scale;

		// The mip chain, as the CPU version makes it.
		TArray<FMipInfo> Mips;
		uint32 W = TopW, H = TopH, Words = 0;
		for (uint32 M = 0; M < Job.mipCount; ++M)
		{
			const uint32 Count = ((W + 3) / 4) * ((H + 3) / 4) * BlockWords;
			Mips.Add({W, H, Words, Count});
			Words += Count;
			if (W == 1 && H == 1)
			{
				break;
			}
			W = FMath::Max(1u, W / 2);
			H = FMath::Max(1u, H / 2);
		}

		FRDGBuilder GraphBuilder(RHICmdList);
		FRDGBufferRef Source = GraphBuilder.CreateBuffer(FRDGBufferDesc::CreateStructuredDesc(sizeof(uint32), Job.width * Job.height), TEXT("Noolith.TextureSource"));
		GraphBuilder.QueueBufferUpload(Source, Job.rgba.data(), Job.rgba.size(), ERDGInitialDataFlags::NoCopy);

		auto Image = [&GraphBuilder](uint32 Width, uint32 Height, const TCHAR* Name)
		{
			return GraphBuilder.CreateBuffer(FRDGBufferDesc::CreateStructuredDesc(sizeof(float) * 4, Width * Height), Name);
		};

		// Upscale (the top mip)
		FRDGBufferRef Top = Image(TopW, TopH, TEXT("Noolith.TextureTop"));
		{
			FUpscaleCS::FParameters* P = GraphBuilder.AllocParameters<FUpscaleCS::FParameters>();
			P->SrcPixels = GraphBuilder.CreateSRV(Source);
			P->SrcSize = FUintVector2(Job.width, Job.height);
			P->Scale = Job.scale;
			P->Dst = GraphBuilder.CreateUAV(Top);
			FComputeShaderUtils::AddPass(GraphBuilder, RDG_EVENT_NAME("Noolith Upscale"), TShaderMapRef<FUpscaleCS>(ShaderMap), P,
				FComputeShaderUtils::GetGroupCount(FIntPoint(TopW, TopH), FIntPoint(8, 8)));
		}
		// Sharpen and contrast (colour textures)
		if (Job.colour && (Job.sharpen > 0.0f || Job.contrast != 1.0f))
		{
			FRDGBufferRef Sharp = Image(TopW, TopH, TEXT("Noolith.TextureSharp"));
			FSharpenCS::FParameters* P = GraphBuilder.AllocParameters<FSharpenCS::FParameters>();
			P->Src = GraphBuilder.CreateSRV(Top);
			P->Size = FUintVector2(TopW, TopH);
			P->Amount = Job.sharpen;
			P->Contrast = Job.contrast;
			P->Dst = GraphBuilder.CreateUAV(Sharp);
			FComputeShaderUtils::AddPass(GraphBuilder, RDG_EVENT_NAME("Noolith Sharpen"), TShaderMapRef<FSharpenCS>(ShaderMap), P,
				FComputeShaderUtils::GetGroupCount(FIntPoint(TopW, TopH), FIntPoint(8, 8)));
			Top = Sharp;
		}

		FRDGBufferRef Blocks = GraphBuilder.CreateBuffer(FRDGBufferDesc::CreateStructuredDesc(sizeof(uint32), FMath::Max(1u, Words)), TEXT("Noolith.TextureBlocks"));
		FRDGBufferRef Level = Top;
		for (int32 M = 0; M < Mips.Num(); ++M)
		{
			if (M > 0)
			{
				FRDGBufferRef Smaller = Image(Mips[M].Width, Mips[M].Height, TEXT("Noolith.TextureMip"));
				FDownsampleCS::FParameters* P = GraphBuilder.AllocParameters<FDownsampleCS::FParameters>();
				P->Src = GraphBuilder.CreateSRV(Level);
				P->Size = FUintVector2(Mips[M - 1].Width, Mips[M - 1].Height);
				P->DstSize = FUintVector2(Mips[M].Width, Mips[M].Height);
				P->Dst = GraphBuilder.CreateUAV(Smaller);
				FComputeShaderUtils::AddPass(GraphBuilder, RDG_EVENT_NAME("Noolith Mip"), TShaderMapRef<FDownsampleCS>(ShaderMap), P,
					FComputeShaderUtils::GetGroupCount(FIntPoint(Mips[M].Width, Mips[M].Height), FIntPoint(8, 8)));
				Level = Smaller;
			}
			FCompressCS::FParameters* P = GraphBuilder.AllocParameters<FCompressCS::FParameters>();
			P->Src = GraphBuilder.CreateSRV(Level);
			P->Size = FUintVector2(Mips[M].Width, Mips[M].Height);
			P->Format = Format;
			P->WordOffset = Mips[M].WordOffset;
			P->Out = GraphBuilder.CreateUAV(Blocks);
			FComputeShaderUtils::AddPass(GraphBuilder, RDG_EVENT_NAME("Noolith Compress"), TShaderMapRef<FCompressCS>(ShaderMap), P,
				FComputeShaderUtils::GetGroupCount(FIntPoint((Mips[M].Width + 3) / 4, (Mips[M].Height + 3) / 4), FIntPoint(8, 8)));
		}

		FRHIGPUBufferReadback Readback(TEXT("Noolith.TextureReadback"));
		AddEnqueueCopyPass(GraphBuilder, &Readback, Blocks, Words * sizeof(uint32));
		GraphBuilder.Execute();

		RHICmdList.SubmitCommandsAndFlushGPU();
		RHICmdList.BlockUntilGPUIdle();
		for (int32 Tries = 0; !Readback.IsReady() && Tries < 1000; ++Tries)
		{
			FPlatformProcess::Sleep(0.001f);
		}
		if (!Readback.IsReady())
		{
			return false;
		}
		const uint8* Data = static_cast<const uint8*>(Readback.Lock(Words * sizeof(uint32)));
		if (!Data)
		{
			return false;
		}
		Result.width = TopW;
		Result.height = TopH;
		Result.data.assign(Data, Data + Words * sizeof(uint32));
		Readback.Unlock();
		Result.mips.clear();
		for (const FMipInfo& Mip : Mips)
		{
			noolith::NtexMip Out;
			Out.width = Mip.Width;
			Out.height = Mip.Height;
			Out.depth = 1;
			Out.dataSize = static_cast<std::uint64_t>(Mip.Words) * sizeof(uint32);
			Result.mips.push_back(Out);
		}
		return true;
	}
}

bool NoolithGpuTexturesAvailable()
{
	return CVarNoolithGpuTextures.GetValueOnAnyThread() != 0 && GDynamicRHI != nullptr && FApp::CanEverRender() &&
		GMaxRHIFeatureLevel >= ERHIFeatureLevel::SM5 && !IsRunningCommandlet();
}

bool NoolithGpuEnhanceTexture(const noolith::GpuTextureJob& Job, noolith::GpuTextureResult& Result)
{
	if (!NoolithGpuTexturesAvailable() || Job.width == 0 || Job.height == 0 || Job.rgba.size() != static_cast<size_t>(Job.width) * Job.height * 4)
	{
		return false;
	}
	// One texture at a time on the graphics card (the converter's other threads wait here).
	static FCriticalSection GpuLock;
	FScopeLock Scope(&GpuLock);

	struct FState
	{
		noolith::GpuTextureJob Job;
		noolith::GpuTextureResult Result;
		bool bOk = false;
		FEvent* Done = FPlatformProcess::GetSynchEventFromPool(true);
		~FState() { FPlatformProcess::ReturnSynchEventToPool(Done); }
	};
	TSharedRef<FState, ESPMode::ThreadSafe> State = MakeShared<FState, ESPMode::ThreadSafe>();
	State->Job = Job;

	auto Enqueue = [State]()
	{
		ENQUEUE_RENDER_COMMAND(NoolithGpuEnhanceTexture)([State](FRHICommandListImmediate& RHICmdList)
		{
			State->bOk = NoolithGpuTextures::Run(RHICmdList, State->Job, State->Result);
			State->Done->Trigger();
		});
	};
	if (IsInGameThread())
	{
		Enqueue();
		FlushRenderingCommands();
	}
	else
	{
		AsyncTask(ENamedThreads::GameThread, Enqueue); // render commands are sent from the game thread
	}
	// Give up after two minutes (e.g. the editor closing): the CPU does the texture instead.
	if (!State->Done->Wait(120000) || !State->bOk)
	{
		return false;
	}
	Result = MoveTemp(State->Result);
	return true;
}
