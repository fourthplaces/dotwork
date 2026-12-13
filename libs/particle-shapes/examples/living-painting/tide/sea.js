// Sea studies' composition: the five editions of studies.js, then curls.js as the sixth.
//   sea(art, profile) -> the `full` impact tide.js takes, { ocean, full, editions, draw }
// art is the reference's raw 960x720 RGBA, profile what field.js's extractTide() returned.
import { studies } from './studies.js';
import { curls } from './curls.js';

export function sea(art, profile) {
  const series = studies(art, profile);
  const curl = curls(art, profile);
  const curlIndex = series.editions.length;
  return {
    ...series,
    editions: [...series.editions, 'Curls'],
    draw(t, controls, put) {
      if (controls.edition === curlIndex) curl(t, controls, put);
      else series.draw(t, controls, put);
    },
  };
}
