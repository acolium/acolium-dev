function run(){const o={};for(let i=0;i<30000;i++)o['key'+(i%500)]=(o['key'+(i%500)]||0)+i;let s=0;for(const k of Object.keys(o))s+=o[k];return s;}run()
