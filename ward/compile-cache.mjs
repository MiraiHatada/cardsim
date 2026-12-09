// tsc と oxlint の検査の外にある。`.ts` にすると型を剥がす道具を毎回読み込むので、`.mjs` にする。
import * as module from "node:module";

module.enableCompileCache();
