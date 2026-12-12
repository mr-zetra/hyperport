RWStructuredBuffer<uint> output_buffer : register(u0);

[numthreads(8, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    output_buffer[id.x] = id.x * 3 + 1;
}
