import {dirname,resolve} from "node:path";

const manifest=(path:string)=>resolve(import.meta.dir,"..",path);

/** The dependencies of a service, as locked. */
export function metadata(path:string):string{
 const result=Bun.spawnSync(["cargo","metadata","--format-version","1","--locked","--filter-platform","x86_64-unknown-linux-gnu","--manifest-path",manifest(path)]);
 if(result.exitCode!==0)throw new Error(result.stderr.toString());
 return result.stdout.toString();
}

/** The copy of the PeliGames repository that Cargo uses for the kit of the add-ons. */
export function peligames():string{
 const {packages}=JSON.parse(metadata("addons/anr/service/Cargo.toml"));
 const kit=packages.find((item:{name:string})=>item.name==="peligames-addon-kit");
 if(!kit)throw new Error("The add-on kit was not found.");
 return resolve(dirname(kit.manifest_path),"../../..");
}
