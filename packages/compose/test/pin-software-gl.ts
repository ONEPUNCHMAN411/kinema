/**
 * Pin every test render to software GL.
 *
 * Unset KINEMA_GL means auto: probe the page's renderer and bake on the GPU when the machine has
 * one. That is what a film bake should do, but the pixel and hash expectations in the tests were
 * recorded on SwiftShader, so the suite asks for software explicitly. Preloaded by bunfig.toml,
 * before any test file loads.
 */
process.env.KINEMA_GL = 'software';
