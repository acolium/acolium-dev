function run(){const t='a-b-c-d-e-f-'.repeat(200);let s=0;for(let i=0;i<100;i++)s+=t.replaceAll('-','+').length;return s;}run()
