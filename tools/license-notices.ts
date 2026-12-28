#!/usr/bin/env bun
// Writes to licenses/generated/ the notices of the Rust libraries, which go in every package.
import {mkdtemp,readdir,rm,writeFile} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join,resolve} from "node:path";
import {metadata,peligames} from "./peligames";

type Package={source:string|null;manifest_path:string};
const own="git+https://github.com/pelicanux/PeliGames";
const root=resolve(import.meta.dir,"..");
const work=await mkdtemp(join(tmpdir(),"pg-addons-licenses-"));
try{
 const files=[];
 for(const id of (await readdir(join(root,"addons"))).sort()){
  const file=join(work,`${id}.json`);
  const graph=JSON.parse(metadata(`addons/${id}/service/Cargo.toml`));
  // The libraries of PeliGames itself are covered by the LICENSE of the package.
  graph.packages=graph.packages.filter((item:Package)=>!item.source?.startsWith(own)||item.manifest_path.includes("/third_party/"));
  await writeFile(file,JSON.stringify(graph));
  files.push(file);
 }
 const generator=join(peligames(),"scripts/generate-license-notices.ts");
 const result=Bun.spawnSync(["bun",generator,"--output-dir",join(root,"licenses/generated"),...files],{stdout:"inherit",stderr:"inherit"});
 process.exitCode=result.exitCode;
}finally{await rm(work,{recursive:true,force:true});}
