import { Composition, Fill, useFrame } from '../../src/index.ts';
import { ThreeCanvas, addLitCube, LIT_CUBE_CAMERA } from '../../src/three/index.ts';

function Cube() {
  const frame = useFrame();
  return (
    <Fill style={{ background: '#ffffff' }}>
      <ThreeCanvas
        camera={{ fov: 40, position: LIT_CUBE_CAMERA.position, lookAt: LIT_CUBE_CAMERA.lookAt }}
        setup={(scene) => {
          addLitCube(scene);
        }}
        update={({ scene }) => {
          scene.rotation.y = frame * 0.05;
        }}
      />
    </Fill>
  );
}

export default function Root() {
  return <Composition id="cube3d" width={480} height={270} fps={30} durationInFrames={30} component={Cube} />;
}
