/** The part of WebGPU the film renderer uses, typed here so no package is needed for it. */
export type GPUBuffer = { size: number; destroy(): void; mapAsync(mode: number): Promise<void>; getMappedRange(): ArrayBuffer; unmap(): void };
export type GPUTexture = { destroy(): void; createView(o?: { dimension?: string }): object };
export type GPUTextureFormat = string; export type GPUTextureSampleType = string; export type GPUBufferBindingType = string;
export type GPUBindGroup = object; export type GPUBindGroupLayout = object; export type GPUComputePipeline = object; export type GPUBindGroupEntry = { binding: number; resource: unknown }; export type GPUBindGroupLayoutEntry = { binding: number; visibility: number; buffer?: { type: string }; texture?: { sampleType?: string; viewDimension?: string }; sampler?: object };
interface Pass { setBindGroup(i: number, g: object): void; setPipeline(p: object): void; dispatchWorkgroups(x: number, y?: number, z?: number): void; end(): void }
interface Encoder { copyTextureToBuffer(a: { texture: GPUTexture; origin: number[] }, b: { buffer: GPUBuffer; bytesPerRow: number }, size: number[]): void; copyTextureToTexture(a: { texture: GPUTexture }, b: { texture: GPUTexture }, size: number[]): void; clearBuffer(b: GPUBuffer, at?: number, n?: number): void; beginComputePass(): Pass; copyBufferToBuffer(a: GPUBuffer, i: number, b: GPUBuffer, j: number, n: number): void; finish(): object }
export interface GPUDevice {
  lost: Promise<{ message: string; reason: string }>; onuncapturederror: ((e: { error: { message: string } }) => void) | null;
  queue: { writeBuffer(b: GPUBuffer, at: number, d: ArrayBuffer, from?: number, n?: number): void; writeTexture(to: { texture: GPUTexture; origin?: number[] }, d: ArrayBufferView, l: { bytesPerRow: number; rowsPerImage?: number }, size: number[]): void; submit(c: object[]): void; onSubmittedWorkDone(): Promise<void> };
  createBuffer(o: { size: number; usage: number }): GPUBuffer; createTexture(o: { size: number[]; format: string; usage: number; dimension?: string }): GPUTexture; createSampler(o: object): object; createBindGroupLayout(o: { entries: GPUBindGroupLayoutEntry[] }): object; createPipelineLayout(o: object): object; createBindGroup(o: { layout: object; entries: GPUBindGroupEntry[] }): object; createCommandEncoder(): Encoder; createComputePipelineAsync(o: object): Promise<object>;
  createShaderModule(o: { code: string }): { getCompilationInfo(): Promise<{ messages: Array<{ type: string; lineNum: number; linePos: number; message: string }> }> }; destroy(): void;
}
export interface GPU { requestAdapter(o: { powerPreference: string }): Promise<{ limits: Record<string, number>; requestDevice(o: { requiredLimits: Record<string, number> }): Promise<GPUDevice> } | null> }
