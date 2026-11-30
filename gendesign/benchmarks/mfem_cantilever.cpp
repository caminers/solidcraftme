// Independent MFEM isotropic reference fixture. This benchmark is an external
// executable, not a dependency of the Rust application or SolidCraft host.
#include "mfem.hpp"
#include <cstdlib>
#include <iomanip>
#include <iostream>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const int n = std::atoi(argv[1]);
    if (n < 2 || n > 10) return 2;
    const int nx=4*n, ny=n, nz=n;
    mfem::Mesh mesh=mfem::Mesh::MakeCartesian3D(nx,ny,nz,mfem::Element::HEXAHEDRON,8.0,1.0,1.0,false);
    mfem::H1_FECollection fec(1,3);
    mfem::FiniteElementSpace space(&mesh,&fec,3);
    mfem::Array<int> essential_markers(mesh.bdr_attributes.Max()); essential_markers=0;
    essential_markers[4]=1; // x=0 is boundary attribute 5
    mfem::Array<int> essential; space.GetEssentialTrueDofs(essential_markers,essential);
    mfem::Array<int> load_markers(mesh.bdr_attributes.Max());load_markers=0;
    load_markers[2]=1; // x=8 is boundary attribute 3
    mfem::Vector traction_vector(3);traction_vector=0.0;traction_vector[1]=-1.0;
    mfem::VectorConstantCoefficient traction(traction_vector);
    mfem::LinearForm load(&space);
    load.AddBoundaryIntegrator(new mfem::VectorBoundaryLFIntegrator(traction),load_markers);
    load.Assemble();
    constexpr double e=2e9,nu=0.3;
    mfem::ConstantCoefficient lambda(e*nu/((1+nu)*(1-2*nu))),mu(e/(2*(1+nu)));
    mfem::BilinearForm form(&space);form.AddDomainIntegrator(new mfem::ElasticityIntegrator(lambda,mu));form.Assemble();
    mfem::GridFunction displacement(&space);displacement=0.0;
    mfem::SparseMatrix matrix;mfem::Vector x,b;
    form.FormLinearSystem(essential,displacement,load,matrix,x,b);
    mfem::GSSmoother preconditioner(matrix);
    mfem::CGSolver solver;solver.SetOperator(matrix);solver.SetPreconditioner(preconditioner);solver.SetRelTol(1e-10);solver.SetAbsTol(0.0);solver.SetMaxIter(20000);solver.SetPrintLevel(0);solver.Mult(b,x);
    if (!solver.GetConverged()) { std::cerr << "MFEM_NONCONVERGED\n"; return 1; }
    mfem::Vector residual(b.Size());matrix.Mult(x,residual);residual-=b;
    const double relative=residual.Norml2()/b.Norml2();
    form.RecoverFEMSolution(x,load,displacement);
    std::cout << std::setprecision(17) << "{\"fixture\":\"uniform_traction_cantilever_v1\",\"mesh\":[" << nx << "," << ny << "," << nz << "],\"nodes\":" << mesh.GetNV() << ",\"cells\":" << mesh.GetNE() << ",\"applied_work_j\":" << (load*displacement) << ",\"free_relative_residual\":" << relative << ",\"iterations\":" << solver.GetNumIterations() << "}\n";
    return relative <= 1e-8 ? 0 : 1;
}
