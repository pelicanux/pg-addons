import {expect,test} from "bun:test";
import {readdirSync,readFileSync} from "node:fs";
import {join,resolve} from "node:path";

const addons=resolve(import.meta.dir,"../addons");
const languages=["en","pt-BR"];

/** The localized texts of a page, by place: a language left out makes the Hub show another one. */
function texts(value:unknown,place:string,found=new Map<string,Record<string,unknown>>()){
 if(value===null||typeof value!=="object")return found;
 const fields=value as Record<string,unknown>;
 if(languages.some(language=>language in fields))found.set(place,fields);
 else for(const [name,item] of Object.entries(fields))texts(item,`${place}.${name}`,found);
 return found;
}
const size=(text:unknown)=>Array.isArray(text)?text.length:text===undefined?0:1;

for(const id of readdirSync(addons))test(`${id}: the store page is written in all of its languages`,()=>{
 const found=texts(JSON.parse(readFileSync(join(addons,id,"store.json"),"utf8")),id);
 expect(found.size).toBeGreaterThan(0);
 for(const [place,text] of found){
  expect(size(text.en),place).toBeGreaterThan(0);
  expect(size(text["pt-BR"]),place).toBe(size(text.en));
 }
});
